-- Date de sortie des titres, trouvée une fois par un appareil et gardée pour tous ceux du compte.
CREATE TABLE released (
    user_id   bigint NOT NULL REFERENCES users ON DELETE CASCADE,
    track_id  text NOT NULL,
    day       text NOT NULL,
    PRIMARY KEY (user_id, track_id)
);
