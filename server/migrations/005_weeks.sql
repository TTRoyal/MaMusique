-- Playlists de la semaine, communes aux appareils : le premier qui les calcule les fixe. `day` : le lundi.
CREATE TABLE weeks (
    user_id  bigint NOT NULL REFERENCES users ON DELETE CASCADE,
    day      bigint NOT NULL,
    data     jsonb NOT NULL,
    PRIMARY KEY (user_id, day)
);
