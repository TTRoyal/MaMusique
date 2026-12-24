-- Styles des titres et des artistes, lus dans les annuaires publics (src/styles.rs). Aucun lien avec un compte.
CREATE TABLE styles (
    source  text NOT NULL,
    name    text NOT NULL,
    tags    jsonb NOT NULL,
    at      timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (source, name)
);
