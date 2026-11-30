-- Rhenium Idempotent Seed Script (PostgreSQL 16)
-- Must stay safe to re-run repeatedly (`INSERT ... ON CONFLICT DO NOTHING`).
-- Populate roles, baseline permissions, supported languages, and default admin after `0001_init.sql`.

SELECT 1;
