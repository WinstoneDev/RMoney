-- P2 à P5 : catégories, liens, rapprochement, budget, scénarios, réglages.
CREATE TABLE categories (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL UNIQUE COLLATE NOCASE,
    kind TEXT NOT NULL CHECK (kind IN ('income', 'expense'))
) STRICT;

INSERT INTO categories (name, kind) VALUES
    ('Logement', 'expense'), ('Courses', 'expense'), ('Restaurants', 'expense'),
    ('Transports', 'expense'), ('Santé', 'expense'), ('Abonnements', 'expense'),
    ('Loisirs', 'expense'), ('Achats', 'expense'), ('Impôts et frais', 'expense'),
    ('Voyages', 'expense'), ('Revenus', 'income'), ('Autres entrées', 'income');

CREATE TABLE rules (
    id INTEGER PRIMARY KEY,
    pattern TEXT NOT NULL UNIQUE,
    category_id INTEGER NOT NULL REFERENCES categories (id) ON DELETE CASCADE
) STRICT;

CREATE TABLE transfers (id INTEGER PRIMARY KEY) STRICT;

ALTER TABLE transactions ADD COLUMN transfer_id INTEGER REFERENCES transfers (id) ON DELETE SET NULL;
ALTER TABLE transactions ADD COLUMN refund_of INTEGER REFERENCES transactions (id) ON DELETE SET NULL;
ALTER TABLE transactions ADD COLUMN category_id INTEGER REFERENCES categories (id) ON DELETE SET NULL;
CREATE INDEX transactions_transfer ON transactions (transfer_id) WHERE transfer_id IS NOT NULL;
CREATE INDEX transactions_refund ON transactions (refund_of) WHERE refund_of IS NOT NULL;
CREATE INDEX transactions_category ON transactions (category_id);

-- Supprimer une jambe délie l'autre : un virement a toujours deux écritures.
CREATE TRIGGER transfer_broken AFTER DELETE ON transactions
WHEN OLD.transfer_id IS NOT NULL
BEGIN
    DELETE FROM transfers WHERE id = OLD.transfer_id;
END;

CREATE TABLE statements (
    id INTEGER PRIMARY KEY,
    account_id INTEGER NOT NULL REFERENCES accounts (id) ON DELETE CASCADE,
    on_date TEXT NOT NULL,
    balance_minor INTEGER NOT NULL,
    UNIQUE (account_id, on_date)
) STRICT;

-- L'enveloppe vaut à partir de month_from, jusqu'à la suivante.
CREATE TABLE envelopes (
    category_id INTEGER NOT NULL REFERENCES categories (id) ON DELETE CASCADE,
    currency TEXT NOT NULL,
    month_from TEXT NOT NULL,
    amount_minor INTEGER NOT NULL CHECK (amount_minor >= 0),
    PRIMARY KEY (category_id, currency, month_from)
) STRICT;

CREATE TABLE recurrences (
    id INTEGER PRIMARY KEY,
    account_id INTEGER NOT NULL REFERENCES accounts (id) ON DELETE CASCADE,
    merchant TEXT NOT NULL,
    label TEXT NOT NULL,
    amount_minor INTEGER NOT NULL,
    period TEXT NOT NULL CHECK (period IN ('weekly', 'monthly', 'quarterly', 'yearly')),
    anchor TEXT NOT NULL,
    ended_on TEXT,
    category_id INTEGER REFERENCES categories (id) ON DELETE SET NULL
) STRICT;

CREATE TABLE ignored_recurrences (
    account_id INTEGER NOT NULL REFERENCES accounts (id) ON DELETE CASCADE,
    merchant TEXT NOT NULL,
    PRIMARY KEY (account_id, merchant)
) STRICT;

CREATE TABLE reserves (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL,
    currency TEXT NOT NULL,
    target_minor INTEGER NOT NULL CHECK (target_minor > 0),
    saved_minor INTEGER NOT NULL CHECK (saved_minor >= 0),
    due_on TEXT,
    yearly INTEGER NOT NULL CHECK (yearly IN (0, 1))
) STRICT;

CREATE TABLE scenarios (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL,
    currency TEXT NOT NULL,
    salary INTEGER NOT NULL,
    bonus_yearly INTEGER NOT NULL,
    other_income INTEGER NOT NULL,
    housing INTEGER NOT NULL,
    living INTEGER NOT NULL,
    setup_cost INTEGER NOT NULL,
    car_monthly INTEGER NOT NULL,
    car_target INTEGER NOT NULL,
    -- Taux saisi vers rate_base, en milliardièmes ; jamais de valeur par défaut.
    rate_nano INTEGER,
    rate_on TEXT,
    rate_base TEXT,
    notes TEXT NOT NULL,
    CHECK ((rate_nano IS NULL) = (rate_on IS NULL) AND (rate_nano IS NULL) = (rate_base IS NULL))
) STRICT;

CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL) STRICT;
