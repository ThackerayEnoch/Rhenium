SELECT setval(
    pg_get_serial_sequence('problem', 'id'),
    GREATEST(1000, COALESCE((SELECT MAX(id) + 1 FROM problem), 1000)),
    false
);
