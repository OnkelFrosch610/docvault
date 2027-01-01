-- Migration 002: Add optional AI-suggested filename to ai_suggestions
ALTER TABLE ai_suggestions ADD COLUMN suggested_file_name TEXT NULL;
