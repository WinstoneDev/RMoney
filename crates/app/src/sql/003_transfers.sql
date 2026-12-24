-- Catégorie hors budget pour un virement dont l'autre compte n'est pas suivi.
ALTER TABLE categories ADD COLUMN internal INTEGER NOT NULL DEFAULT 0 CHECK (internal IN (0, 1));

INSERT INTO categories (name, kind, internal) VALUES ('Virement entre comptes', 'expense', 1)
ON CONFLICT (name) DO UPDATE SET internal = 1;
