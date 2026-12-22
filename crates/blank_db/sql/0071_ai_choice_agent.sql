-- The AI the chosen model and effort belong to. A choice is never handed to another AI.
ALTER TABLE blank_core.ai_choice ADD COLUMN agent text;
