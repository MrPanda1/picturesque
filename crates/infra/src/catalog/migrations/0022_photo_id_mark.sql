-- Photo ids are never reused (station testing, 2026-12-12). Image URLs
-- name photos by id, and a web view keeps showing the image it already
-- has for a URL, so a photo given the id of one rejected or printed
-- before showed that photo's thumbnail. `photo.id` is a plain rowid,
-- which SQLite reuses after the highest row is deleted.
--
-- Rebuilding `photo` with AUTOINCREMENT would mean rebuilding every
-- table that references it. Instead this single row keeps the highest
-- id ever given; new photos get the next one (`insert_photo`), and the
-- trigger keeps the mark up to date whatever inserts a photo.

CREATE TABLE photo_id_mark (
    one     INTEGER PRIMARY KEY CHECK (one = 1),
    last_id INTEGER NOT NULL
);

INSERT INTO photo_id_mark (one, last_id) SELECT 1, coalesce(max(id), 0) FROM photo;

CREATE TRIGGER photo_id_mark_after_insert AFTER INSERT ON photo
BEGIN
    UPDATE photo_id_mark SET last_id = max(last_id, NEW.id) WHERE one = 1;
END;
