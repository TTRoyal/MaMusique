-- Mix du jour, commun aux appareils : le premier qui le calcule le fixe pour la journée.
CREATE TABLE mixes (
    user_id  bigint NOT NULL REFERENCES users ON DELETE CASCADE,
    day      bigint NOT NULL,
    data     jsonb NOT NULL,
    PRIMARY KEY (user_id, day)
);
