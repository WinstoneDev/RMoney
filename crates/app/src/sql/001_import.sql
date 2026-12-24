-- P1 : comptes, lots d'import et opérations.
CREATE TABLE accounts (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL UNIQUE COLLATE NOCASE,
    currency TEXT NOT NULL,
    -- Solde au début de la journée opening_on.
    opening_minor INTEGER NOT NULL,
    opening_on TEXT NOT NULL
) STRICT;

CREATE TABLE imports (
    id INTEGER PRIMARY KEY,
    account_id INTEGER NOT NULL REFERENCES accounts (id),
    file_name TEXT NOT NULL,
    imported_on TEXT NOT NULL
) STRICT;

CREATE TABLE transactions (
    id INTEGER PRIMARY KEY,
    account_id INTEGER NOT NULL REFERENCES accounts (id),
    booked_on TEXT NOT NULL,
    value_on TEXT,
    amount_minor INTEGER NOT NULL,
    label TEXT NOT NULL,
    -- Majuscules sans accents : recherche, règles et récurrences.
    label_norm TEXT NOT NULL,
    external_id TEXT,
    -- Empreinte d'origine, conservée si l'utilisateur corrige le libellé.
    dedup_key TEXT NOT NULL,
    import_id INTEGER REFERENCES imports (id) ON DELETE CASCADE
) STRICT;

CREATE UNIQUE INDEX transactions_external ON transactions (account_id, external_id)
    WHERE external_id IS NOT NULL;
CREATE INDEX transactions_booked ON transactions (booked_on, id);
-- Couvrant : les soldes se calculent sans lire la table.
CREATE INDEX transactions_account ON transactions (account_id, booked_on, amount_minor);
CREATE INDEX transactions_import ON transactions (import_id);
