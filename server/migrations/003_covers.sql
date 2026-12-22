-- Photo choisie pour une playlist, réduite par l'app. Une seule par playlist : la nouvelle remplace l'ancienne.
CREATE TABLE covers (
    user_id      bigint NOT NULL REFERENCES users ON DELETE CASCADE,
    playlist_id  text NOT NULL,
    data         bytea NOT NULL,
    PRIMARY KEY (user_id, playlist_id)
);
