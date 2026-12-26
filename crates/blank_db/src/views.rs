//! Reading a list's board and calendar rows, and how their cards or items move.

use anyhow::Context;
use blank_core::{
    BoardCardRow, BoardMove, BoardPage, CalendarAdd, CalendarAddEnd, CalendarItemRow, CalendarPage,
    DayMove, EditDecl, FieldKind, Filter, Json, LinkMove, SheetRef, SpanColumn, SpanMove,
    TimelinePage, TimelineRow,
};
use sqlx::PgConnection;

use crate::Database;

/// Which rows of a list's board or calendar call to read: the process, search words and
/// filters a person narrowed the list by. It has no `Debug`, so that a search text or a
/// filter's values is never printed by accident.
pub struct ListNarrow {
    /// The list's id.
    pub list: String,
    /// The process whose rows to read, when only one.
    pub scope: Option<String>,
    /// Words every matching row must show.
    pub search: Option<String>,
    /// The conditions every matching row must hold.
    pub filters: Vec<Filter>,
}

/// How many cards to read from the start of one board column.
#[derive(Clone, PartialEq, Eq)]
pub struct BoardColumnAsk {
    /// The column's value; `None` for rows with no value.
    pub column: Option<String>,
    /// How many cards to read from the start of the column.
    pub count: u32,
}

/// One board column's cards to read after the cards already shown.
#[derive(Clone, PartialEq, Eq)]
pub struct BoardColumnMore {
    /// The column's value; `None` for rows with no value.
    pub column: Option<String>,
    /// How many cards of the column are already shown.
    pub offset: u32,
    /// How many cards to read after them.
    pub limit: u32,
}

/// Which rows of a list's board to read, and how many cards of each column.
pub struct BoardNarrow {
    /// The list's id.
    pub list: String,
    /// The process whose rows to read, when only one.
    pub scope: Option<String>,
    /// Words every matching row must show.
    pub search: Option<String>,
    /// The conditions every matching row must hold.
    pub filters: Vec<Filter>,
    /// How many cards to read from each column's start; columns not named read 50.
    pub showing: Vec<BoardColumnAsk>,
    /// Row keys to keep among their column's cards even when beyond its first.
    pub include: Vec<Json>,
    /// When set, read one column's cards after the ones already shown.
    pub more: Option<BoardColumnMore>,
}

type BoardRow = (
    Option<String>,
    String,
    String,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    i64,
);

type BoardCardDb = (
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    i64,
);

/// What every board column read narrows by.
#[allow(dead_code)]
struct BoardQuery<'a> {
    list: &'a str,
    scope: Option<&'a str>,
    words: &'a [String],
    filters: &'a str,
    kinds: &'a [String],
}

/// Turns one row `blank.list_board_cards` gave into a card. `None` when the row holds no
/// card, only a column's count.
fn board_card(
    by_value: Option<String>,
    name: Option<String>,
    detail: Option<String>,
    amount: Option<String>,
    row_key: Option<String>,
    open_kind: Option<String>,
    open_key: Option<String>,
    kinds: &[String],
) -> anyhow::Result<Option<BoardCardRow>> {
    let Some(name) = name else {
        return Ok(None);
    };
    let opens = match (open_kind, open_key) {
        (Some(kind), Some(key)) if kinds.iter().any(|known| known == &kind) => {
            Some(SheetRef { kind, key })
        }
        _ => None,
    };
    Ok(Some(BoardCardRow {
        column: by_value,
        name,
        detail: detail.unwrap_or_default(),
        amount: amount.unwrap_or_default(),
        row_key: crate::edits::parse_row_key(row_key.as_deref())?,
        opens,
    }))
}

/// Reads one page of one board column's cards and how many rows the column holds in all.
#[allow(dead_code)]
async fn read_board_column(
    conn: &mut PgConnection,
    query: &BoardQuery<'_>,
    column: Option<&str>,
    offset: u32,
    limit: u32,
) -> anyhow::Result<(u64, Vec<BoardCardRow>)> {
    let rows: Vec<BoardCardDb> = sqlx::query_as(
        "SELECT by_value, name, detail, amount, row_key::text, open_kind, open_key, total \
           FROM blank.list_board_cards($1, $2, $3, $4::text[], $5::jsonb, $6, $7)",
    )
    .bind(query.list)
    .bind(column)
    .bind(query.scope)
    .bind(query.words)
    .bind(query.filters)
    .bind(i32::try_from(offset).unwrap_or(i32::MAX))
    .bind(i32::try_from(limit).unwrap_or(i32::MAX))
    .fetch_all(&mut *conn)
    .await
    .map_err(crate::finds::map_find_error)
    .context("read a board column's cards")?;
    let mut total = 0u64;
    let mut cards = Vec::new();
    for (by_value, name, detail, amount, row_key, open_kind, open_key, count) in rows {
        total = u64::try_from(count).unwrap_or(0);
        if let Some(card) = board_card(
            by_value,
            name,
            detail,
            amount,
            row_key,
            open_kind,
            open_key,
            query.kinds,
        )? {
            cards.push(card);
        }
    }
    Ok((total, cards))
}

/// Reads one row's card on a board by its table row key, when it still matches the
/// column read's tab, search words and filters.
#[allow(dead_code)]
async fn read_board_row(
    conn: &mut PgConnection,
    query: &BoardQuery<'_>,
    key: &Json,
) -> anyhow::Result<Option<BoardCardRow>> {
    let key_text = key.to_string();
    let row: Option<(
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
    )> = sqlx::query_as(
        "SELECT by_value, name, detail, amount, row_key::text, open_kind, open_key \
           FROM blank.list_board_row($1, $2::jsonb, $3, $4::text[], $5::jsonb)",
    )
    .bind(query.list)
    .bind(&key_text)
    .bind(query.scope)
    .bind(query.words)
    .bind(query.filters)
    .fetch_optional(&mut *conn)
    .await
    .map_err(crate::finds::map_find_error)
    .context("read a board card by its row key")?;
    let Some((by_value, name, detail, amount, row_key, open_kind, open_key)) = row else {
        return Ok(None);
    };
    board_card(
        by_value,
        name,
        detail,
        amount,
        row_key,
        open_kind,
        open_key,
        query.kinds,
    )
}

/// Reads a list's board on `conn`, each column with its true count and its first cards.
async fn read_board_paged(
    conn: &mut PgConnection,
    asked: &BoardNarrow,
) -> anyhow::Result<BoardPage> {
    let settings = crate::lists::list_settings(&mut *conn, &asked.list).await?;
    let views = crate::lists::list_views_with(&mut *conn, &asked.list, settings.as_ref()).await?;
    let Some(view) = views.board else {
        return Ok(BoardPage::default());
    };
    let by = view.by;
    let column: Option<(i64, String, String)> = sqlx::query_as(
        "SELECT s.type_id::bigint, t.typname::text, t.typtype::text \
           FROM blank.list_shape($1) s JOIN pg_type t ON t.oid = s.type_id \
          WHERE s.name = $2",
    )
    .bind(&asked.list)
    .bind(&by)
    .fetch_optional(&mut *conn)
    .await
    .context("read the board's by column")?;
    let Some((type_id, type_name, type_kind)) = column else {
        return Ok(BoardPage::default());
    };
    let words = crate::finds::search_words(asked.search.as_deref());
    let filters = crate::finds::filters_to_json(&asked.filters).to_string();
    let kinds = crate::sheets::sheet_kinds(&mut *conn).await?;
    let query = BoardQuery {
        list: &asked.list,
        scope: asked.scope.as_deref(),
        words: &words,
        filters: &filters,
        kinds: &kinds,
    };
    let mut values: Vec<String> = Vec::new();
    if type_kind == "e" {
        values = sqlx::query_scalar::<_, String>(
            "SELECT enumlabel::text FROM pg_enum \
              WHERE enumtypid = $1::bigint::oid ORDER BY enumsortorder",
        )
        .bind(type_id)
        .fetch_all(&mut *conn)
        .await
        .context("read the board column's values")?;
    } else if matches!(type_name.as_str(), "text" | "varchar") {
        let edit = settings.as_ref().and_then(|settings| match settings {
            Json::Object(settings) => match settings.get("edit") {
                Some(Json::Object(edit)) => edit.get(&by),
                _ => None,
            },
            _ => None,
        });
        if let Some(choices) = EditDecl::read(edit).and_then(|decl| decl.choices) {
            values = choices;
        }
    }
    if values.is_empty() {
        values = sqlx::query_scalar::<_, String>(
            "SELECT value FROM blank.list_board_columns($1, $2, $3::text[], $4::jsonb)",
        )
        .bind(&asked.list)
        .bind(asked.scope.as_deref())
        .bind(&words)
        .bind(&filters)
        .fetch_all(&mut *conn)
        .await
        .map_err(crate::finds::map_find_error)
        .context("read the board's column values")?;
    }
    let showing: std::collections::HashMap<Option<&str>, u32> = asked
        .showing
        .iter()
        .map(|shown| (shown.column.as_deref(), shown.count))
        .collect();
    let limit_for = |value: Option<&str>| {
        showing
            .get(&value)
            .copied()
            .unwrap_or(blank_core::BOARD_CARDS)
    };
    if let Some(more) = &asked.more {
        let (count, cards) = read_board_column(
            conn,
            &query,
            more.column.as_deref(),
            more.offset,
            more.limit,
        )
        .await?;
        return Ok(BoardPage {
            move_to: None,
            paged: vec![blank_core::BoardColumnPage {
                value: more.column.clone(),
                count,
                cards,
            }],
            ..Default::default()
        });
    }
    let mut columns = Vec::new();
    let (unset_count, unset_cards) =
        read_board_column(conn, &query, None, 0, limit_for(None)).await?;
    if unset_count > 0 || !unset_cards.is_empty() {
        columns.push(blank_core::BoardColumnPage {
            value: None,
            count: unset_count,
            cards: unset_cards,
        });
    }
    for value in values {
        let (count, cards) =
            read_board_column(conn, &query, Some(&value), 0, limit_for(Some(&value))).await?;
        columns.push(blank_core::BoardColumnPage {
            value: Some(value),
            count,
            cards,
        });
    }
    for key in &asked.include {
        if columns.iter().any(|column| {
            column
                .cards
                .iter()
                .any(|card| card.row_key.as_ref() == Some(key))
        }) {
            continue;
        }
        let Some(card) = read_board_row(conn, &query, key).await? else {
            continue;
        };
        if let Some(column) = columns
            .iter_mut()
            .find(|column| column.value == card.column)
        {
            column.cards.push(card);
        }
    }
    let declaration = crate::edits::list_declaration(&mut *conn, &asked.list).await?;
    let move_to = declaration.and_then(|decl| {
        decl.columns
            .iter()
            .find(|column| column.view_column.as_deref() == Some(by.as_str()))
            .map(|column| BoardMove {
                table: decl.table.clone(),
                column: column.table_column.clone(),
            })
    });
    Ok(BoardPage {
        move_to,
        paged: columns,
        ..Default::default()
    })
}

/// Reads a list's board rows on `conn`.
#[allow(dead_code)]
pub(crate) async fn read_board(
    conn: &mut PgConnection,
    asked: &BoardNarrow,
) -> anyhow::Result<BoardPage> {
    let settings = crate::lists::list_settings(&mut *conn, &asked.list).await?;
    let views = crate::lists::list_views_with(&mut *conn, &asked.list, settings.as_ref()).await?;
    let Some(view) = views.board else {
        return Ok(BoardPage::default());
    };
    let by = view.by;
    let column: Option<(i64, String, String)> = sqlx::query_as(
        "SELECT s.type_id::bigint, t.typname::text, t.typtype::text \
           FROM blank.list_shape($1) s JOIN pg_type t ON t.oid = s.type_id \
          WHERE s.name = $2",
    )
    .bind(&asked.list)
    .bind(&by)
    .fetch_optional(&mut *conn)
    .await
    .context("read the board's by column")?;
    let Some((type_id, type_name, type_kind)) = column else {
        return Ok(BoardPage::default());
    };
    let mut columns = None;
    if type_kind == "e" {
        columns = Some(
            sqlx::query_scalar::<_, String>(
                "SELECT enumlabel::text FROM pg_enum \
                  WHERE enumtypid = $1::bigint::oid ORDER BY enumsortorder",
            )
            .bind(type_id)
            .fetch_all(&mut *conn)
            .await
            .context("read the board column's values")?,
        );
    } else if matches!(type_name.as_str(), "text" | "varchar") {
        let edit = settings.as_ref().and_then(|settings| match settings {
            Json::Object(settings) => match settings.get("edit") {
                Some(Json::Object(edit)) => edit.get(&by),
                _ => None,
            },
            _ => None,
        });
        if let Some(choices) = EditDecl::read(edit).and_then(|decl| decl.choices) {
            columns = Some(choices);
        }
    }
    let words = crate::finds::search_words(asked.search.as_deref());
    let filters = crate::finds::filters_to_json(&asked.filters).to_string();
    let rows: Vec<BoardRow> = sqlx::query_as(
        "SELECT by_value, name, detail, amount, row_key::text, open_kind, open_key, matching \
           FROM blank.list_board_rows($1, $2, $3::text[], $4::jsonb, $5)",
    )
    .bind(&asked.list)
    .bind(asked.scope.as_deref())
    .bind(&words)
    .bind(&filters)
    .bind(i32::try_from(BOARD_ROWS).unwrap_or(i32::MAX))
    .fetch_all(&mut *conn)
    .await
    .map_err(crate::finds::map_find_error)
    .context("read the list's board rows")?;
    let kinds = crate::sheets::sheet_kinds(&mut *conn).await?;
    let matched = rows.first().map(|row| row.7).unwrap_or(0);
    let mut cards = Vec::with_capacity(rows.len());
    for (by_value, name, detail, amount, row_key, open_kind, open_key, _) in rows {
        let opens = match (open_kind, open_key) {
            (Some(kind), Some(key)) if kinds.iter().any(|known| known == &kind) => {
                Some(SheetRef { kind, key })
            }
            _ => None,
        };
        cards.push(BoardCardRow {
            column: by_value,
            name,
            detail,
            amount,
            row_key: crate::edits::parse_row_key(row_key.as_deref())?,
            opens,
        });
    }
    if columns.is_none() {
        let mut found = Vec::new();
        for card in &cards {
            if let Some(value) = &card.column
                && !found.contains(value)
            {
                found.push(value.clone());
            }
        }
        columns = Some(found);
    }
    let declaration = crate::edits::list_declaration(&mut *conn, &asked.list).await?;
    let move_to = declaration.and_then(|decl| {
        decl.columns
            .iter()
            .find(|column| column.view_column.as_deref() == Some(by.as_str()))
            .map(|column| BoardMove {
                table: decl.table.clone(),
                column: column.table_column.clone(),
            })
    });
    let total = (matched > cards.len() as i64).then_some(matched.max(0) as u64);
    Ok(BoardPage {
        columns: columns.unwrap_or_default(),
        cards,
        move_to,
        total,
        paged: Vec::new(),
    })
}

type CalendarRow = (
    String,
    Option<String>,
    Option<i32>,
    Option<String>,
    Option<String>,
    Option<i32>,
    String,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    i64,
);

/// Reads a list's calendar items on `conn`.
pub(crate) async fn read_calendar(
    conn: &mut PgConnection,
    asked: &ListNarrow,
    first_day: String,
    last_day: String,
) -> anyhow::Result<CalendarPage> {
    let settings = crate::lists::list_settings(&mut *conn, &asked.list).await?;
    let views = crate::lists::list_views_with(&mut *conn, &asked.list, settings.as_ref()).await?;
    let Some(view) = views.calendar else {
        return Ok(CalendarPage::default());
    };
    let day = view.day;
    let end_name = view.end;
    let type_name: Option<String> = sqlx::query_scalar(
        "SELECT t.typname::text FROM blank.list_shape($1) s \
           JOIN pg_type t ON t.oid = s.type_id WHERE s.name = $2",
    )
    .bind(&asked.list)
    .bind(&day)
    .fetch_optional(&mut *conn)
    .await
    .context("read the calendar's day column")?;
    let Some(type_name) = type_name else {
        return Ok(CalendarPage::default());
    };
    if !matches!(type_name.as_str(), "date" | "timestamp" | "timestamptz") {
        return Ok(CalendarPage::default());
    }
    let words = crate::finds::search_words(asked.search.as_deref());
    let filters = crate::finds::filters_to_json(&asked.filters).to_string();
    let rows: Vec<CalendarRow> = sqlx::query_as(
        "SELECT day, time_text, minute, end_day, end_time, end_minute, name, detail, \
                row_key::text, open_kind, open_key, matching \
           FROM blank.list_calendar_rows($1, $2::date, $3::date, $4, $5::text[], $6::jsonb, $7)",
    )
    .bind(&asked.list)
    .bind(&first_day)
    .bind(&last_day)
    .bind(asked.scope.as_deref())
    .bind(&words)
    .bind(&filters)
    .bind(i32::try_from(BOARD_ROWS).unwrap_or(i32::MAX))
    .fetch_all(&mut *conn)
    .await
    .map_err(crate::finds::map_find_error)
    .context("read the list's calendar rows")?;
    let kinds = crate::sheets::sheet_kinds(&mut *conn).await?;
    let matched = rows.first().map(|row| row.11).unwrap_or(0);
    let mut items = Vec::with_capacity(rows.len());
    for (
        day,
        time,
        minute,
        end_day,
        end_time,
        end_minute,
        name,
        detail,
        row_key,
        open_kind,
        open_key,
        _,
    ) in rows
    {
        let opens = match (open_kind, open_key) {
            (Some(kind), Some(key)) if kinds.iter().any(|known| known == &kind) => {
                Some(SheetRef { kind, key })
            }
            _ => None,
        };
        items.push(CalendarItemRow {
            day,
            time,
            minute: minute.and_then(|minute| u16::try_from(minute).ok()),
            end_day,
            end_time,
            end_minute: end_minute.and_then(|minute| u16::try_from(minute).ok()),
            name,
            detail,
            row_key: crate::edits::parse_row_key(row_key.as_deref())?,
            opens,
        });
    }
    let declaration = crate::edits::list_declaration(&mut *conn, &asked.list).await?;
    let mut move_day = None;
    let mut add = None;
    if let Some(decl) = declaration
        && let Some(column) = decl
            .columns
            .iter()
            .find(|column| column.view_column.as_deref() == Some(day.as_str()))
    {
        let end_column = end_name.as_deref().and_then(|end| {
            decl.columns
                .iter()
                .find(|column| column.view_column.as_deref() == Some(end))
        });
        move_day = Some(DayMove {
            table: decl.table.clone(),
            column: column.table_column.clone(),
            time: matches!(type_name.as_str(), "timestamp" | "timestamptz"),
            end: end_column.map(|column| SpanColumn {
                column: column.table_column.clone(),
                time: column.spec.kind == FieldKind::Moment,
            }),
        });
        if decl.can_add && matches!(column.spec.kind, FieldKind::Date | FieldKind::Moment) {
            let end = end_name.as_deref().and_then(|name| {
                decl.columns
                    .iter()
                    .find(|column| {
                        column.view_column.as_deref() == Some(name)
                            && matches!(column.spec.kind, FieldKind::Date | FieldKind::Moment)
                    })
                    .map(|column| CalendarAddEnd {
                        field: name.to_string(),
                        column: column.table_column.clone(),
                        time: column.spec.kind == FieldKind::Moment,
                    })
            });
            add = Some(CalendarAdd {
                field: column.view_column.clone().unwrap_or_else(|| day.clone()),
                column: column.table_column.clone(),
                time: column.spec.kind == FieldKind::Moment,
                end,
            });
        }
    }
    let total = (matched > items.len() as i64).then_some(matched.max(0) as u64);
    Ok(CalendarPage {
        items,
        move_day,
        add,
        total,
    })
}

type TimelineDbRow = (
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    String,
    String,
    Vec<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    i64,
);

/// Reads a list's timeline rows on `conn`, for a stretch of days when both are given.
pub(crate) async fn read_timeline(
    conn: &mut PgConnection,
    asked: &ListNarrow,
    first_day: Option<String>,
    last_day: Option<String>,
) -> anyhow::Result<TimelinePage> {
    let settings = crate::lists::list_settings(&mut *conn, &asked.list).await?;
    let views = crate::lists::list_views_with(&mut *conn, &asked.list, settings.as_ref()).await?;
    let Some(view) = views.timeline else {
        return Ok(TimelinePage::default());
    };
    let words = crate::finds::search_words(asked.search.as_deref());
    let filters = crate::finds::filters_to_json(&asked.filters).to_string();
    let rows: Vec<TimelineDbRow> = sqlx::query_as(
        "SELECT row_id, start_day, start_time, end_day, end_time, name, detail, after_ids, \
                row_key::text, open_kind, open_key, matching \
           FROM blank.list_timeline_rows($1, $2::date, $3::date, $4, $5::text[], $6::jsonb, $7)",
    )
    .bind(&asked.list)
    .bind(first_day.as_deref())
    .bind(last_day.as_deref())
    .bind(asked.scope.as_deref())
    .bind(&words)
    .bind(&filters)
    .bind(i32::try_from(BOARD_ROWS).unwrap_or(i32::MAX))
    .fetch_all(&mut *conn)
    .await
    .map_err(crate::finds::map_find_error)
    .context("read the list's timeline rows")?;
    let kinds = crate::sheets::sheet_kinds(&mut *conn).await?;
    let matched = rows.first().map(|row| row.11).unwrap_or(0);
    let mut out = Vec::with_capacity(rows.len());
    for (
        id,
        start,
        start_time,
        end,
        end_time,
        name,
        detail,
        after,
        row_key,
        open_kind,
        open_key,
        _,
    ) in rows
    {
        let opens = match (open_kind, open_key) {
            (Some(kind), Some(key)) if kinds.iter().any(|known| known == &kind) => {
                Some(SheetRef { kind, key })
            }
            _ => None,
        };
        out.push(TimelineRow {
            id,
            start,
            start_time,
            end,
            end_time,
            name,
            detail,
            after,
            row_key: crate::edits::parse_row_key(row_key.as_deref())?,
            opens,
        });
    }
    let declaration = crate::edits::list_declaration(&mut *conn, &asked.list).await?;
    let mut move_span = None;
    let mut link = None;
    if let Some(decl) = declaration {
        let span_column = |name: &str| {
            decl.columns
                .iter()
                .find(|column| column.view_column.as_deref() == Some(name))
                .map(|column| SpanColumn {
                    column: column.table_column.clone(),
                    time: column.spec.kind == FieldKind::Moment,
                })
        };
        let start = span_column(&view.start);
        let end = view.end.as_deref().and_then(span_column);
        if start.is_some() || end.is_some() {
            move_span = Some(SpanMove {
                table: decl.table.clone(),
                start,
                end,
            });
        }
        if let Some(after) = view.after.as_deref()
            && let Some(column) = decl
                .columns
                .iter()
                .find(|column| column.view_column.as_deref() == Some(after))
        {
            link = Some(LinkMove {
                table: decl.table.clone(),
                column: column.table_column.clone(),
            });
        }
    }
    let total = (matched > out.len() as i64).then_some(matched.max(0) as u64);
    Ok(TimelinePage {
        rows: out,
        move_span,
        link,
        total,
    })
}

/// How many rows or items a board or calendar call returns at most.
pub const BOARD_ROWS: u32 = 500;

impl Database {
    /// Reads a list's timeline rows, narrowed by a process, search words and filters,
    /// for a stretch of days from `first_day` to `last_day`, both included, when given.
    pub fn timeline(
        &self,
        asked: ListNarrow,
        first_day: Option<String>,
        last_day: Option<String>,
    ) -> impl Future<Output = anyhow::Result<TimelinePage>> + Send + 'static {
        let db = self.clone();
        self.run(async move {
            crate::lists::read_only(&db, async |conn| {
                read_timeline(&mut *conn, &asked, first_day, last_day).await
            })
            .await
            .context("read the list's timeline")
        })
    }

    /// Reads a list's board rows, narrowed by a process, search words and filters.
    pub fn board(
        &self,
        asked: BoardNarrow,
    ) -> impl Future<Output = anyhow::Result<BoardPage>> + Send + 'static {
        let db = self.clone();
        self.run(async move {
            crate::lists::read_only(&db, async |conn| read_board_paged(&mut *conn, &asked).await)
                .await
                .context("read the list's board")
        })
    }

    /// Reads a list's calendar items whose day falls from `first_day` to `last_day`,
    /// both included, narrowed by a process, search words and filters.
    pub fn calendar(
        &self,
        asked: ListNarrow,
        first_day: String,
        last_day: String,
    ) -> impl Future<Output = anyhow::Result<CalendarPage>> + Send + 'static {
        let db = self.clone();
        self.run(async move {
            crate::lists::read_only(&db, async |conn| {
                read_calendar(&mut *conn, &asked, first_day, last_day).await
            })
            .await
            .context("read the list's calendar")
        })
    }
}
