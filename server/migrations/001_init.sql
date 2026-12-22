-- Un utilisateur = un compte SB'Music.
CREATE TABLE users (
    id          bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    sb_id       text NOT NULL UNIQUE,
    created_at  timestamptz NOT NULL DEFAULT now()
);

-- Un appareil connecté. Seule l'empreinte SHA-256 du jeton est gardée.
CREATE TABLE devices (
    user_id       bigint NOT NULL REFERENCES users ON DELETE CASCADE,
    device_id     uuid NOT NULL,
    name          text NOT NULL,
    kind          text NOT NULL,
    token_hash    bytea NOT NULL UNIQUE,
    created_at    timestamptz NOT NULL DEFAULT now(),
    last_seen_at  timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (user_id, device_id)
);

-- Journal des apps (écoutes, « Je n'aime pas »…), en ajout seul. `data` est l'événement tel que
-- l'app l'a écrit : son format peut évoluer sans toucher au serveur.
-- `seq` est l'ordre d'arrivée sur le serveur, qui sert de curseur de synchro.
CREATE TABLE events (
    user_id  bigint NOT NULL REFERENCES users ON DELETE CASCADE,
    uid      uuid NOT NULL,
    seq      bigint GENERATED ALWAYS AS IDENTITY,
    data     jsonb NOT NULL,
    PRIMARY KEY (user_id, uid)
);
CREATE UNIQUE INDEX events_seq ON events (user_id, seq);
