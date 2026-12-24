CREATE TABLE content_manifests (
    content_id TEXT NOT NULL,
    version BIGINT NOT NULL CHECK (version > 0),
    title TEXT NOT NULL,
    object_key TEXT NOT NULL,
    sha256 TEXT NOT NULL CHECK (length(sha256) = 64),
    size_bytes BIGINT NOT NULL CHECK (size_bytes > 0),
    license TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (content_id, version),
    UNIQUE (object_key)
);

INSERT INTO content_manifests (
    content_id,
    version,
    title,
    object_key,
    sha256,
    size_bytes,
    license
) VALUES (
    'demo-player',
    1,
    'Tracer offline demo',
    'demo-player/demo-player-v1.mp4',
    '37a7441dfadc387cd08839680da4a394a1f21742000296da3b62346e5e5966de',
    432943,
    'Synthetic test pattern generated locally; no audio'
);
