
CREATE TABLE IF NOT EXISTS iqps (
    id integer PRIMARY KEY GENERATED ALWAYS AS IDENTITY,
    course_code TEXT NOT NULL DEFAULT '',
    course_name TEXT NOT NULL DEFAULT '',
    year INTEGER NOT NULL,
    exam TEXT NOT NULL DEFAULT '',
    semester VARCHAR NOT NULL DEFAULT '',
    note TEXT NOT NULL DEFAULT '',
    filelink TEXT NOT NULL,
    from_library BOOLEAN DEFAULT FALSE,
    upload_timestamp TIMESTAMP DEFAULT CURRENT_TIMESTAMP,
    approve_status BOOLEAN DEFAULT FALSE,
    approved_by TEXT DEFAULT '',
    is_deleted BOOLEAN DEFAULT FALSE,
    fts_course_details tsvector GENERATED ALWAYS AS (
        to_tsvector('english', course_code || ' ' || course_name)
    ) STORED
);

CREATE INDEX IF NOT EXISTS iqps_fts
    ON iqps USING gin (fts_course_details);

CREATE EXTENSION IF NOT EXISTS pg_trgm;

CREATE INDEX IF NOT EXISTS idx_course_name_trgm
    ON iqps USING gin (course_name gin_trgm_ops);
