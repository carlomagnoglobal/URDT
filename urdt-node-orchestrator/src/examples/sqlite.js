// The example library in SQLite, using Node's built-in node:sqlite (Node 22.13+),
// so the package needs no database dependency and still loads on Node 20.
//
// The database holds the shipped examples plus the changes made to them. Each
// row has an origin: 'built-in' rows follow the JSON files (they are brought up
// to date when a newer version opens the database); 'edited', 'custom' and
// 'removed' rows are the user's and are never overwritten.
import { createHash } from 'node:crypto';
import { jsonLibrary, searchText } from './json.js';

function sqlite() {
  const module = process.getBuiltinModule?.('node:sqlite');
  if (!module) throw new Error('SQLite examples need Node 22.13 or newer; unset URDT_EXAMPLES_DB to use the JSON files');
  return module;
}

const SCHEMA = `
  CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
  CREATE TABLE IF NOT EXISTS categories (position INTEGER NOT NULL, id TEXT PRIMARY KEY, title TEXT NOT NULL);
  CREATE TABLE IF NOT EXISTS examples (
    id TEXT PRIMARY KEY,
    position INTEGER NOT NULL,
    category TEXT NOT NULL,
    use TEXT NOT NULL,
    search TEXT NOT NULL,
    data TEXT NOT NULL,
    origin TEXT NOT NULL CHECK (origin IN ('built-in', 'edited', 'custom', 'removed'))
  );
  CREATE INDEX IF NOT EXISTS examples_by_category ON examples (category, use);
`;

function transaction(db, work) {
  db.exec('BEGIN IMMEDIATE');
  try {
    const result = work();
    db.exec('COMMIT');
    return result;
  } catch (err) {
    db.exec('ROLLBACK');
    throw err;
  }
}

// Bring the shipped rows up to date, only when the shipped examples changed.
function sync(db, categories, shipped) {
  const version = createHash('sha256').update(JSON.stringify([categories, shipped])).digest('hex');
  if (db.prepare("SELECT value FROM meta WHERE key = 'shipped'").get()?.value === version) return;
  transaction(db, () => {
    db.exec("DELETE FROM categories; DELETE FROM examples WHERE origin = 'built-in'");
    const category = db.prepare('INSERT INTO categories VALUES (?, ?, ?)');
    categories.forEach((c, i) => category.run(i, c.id, c.title));
    const insert = db.prepare("INSERT OR IGNORE INTO examples VALUES (?, ?, ?, ?, ?, ?, 'built-in')");
    const place = db.prepare('UPDATE examples SET position = ? WHERE id = ?');
    shipped.forEach((e, i) => {
      insert.run(e.id, i, e.category, e.use, searchText(e), JSON.stringify(e));
      place.run(i, e.id);
    });
    db.prepare("INSERT OR REPLACE INTO meta VALUES ('shipped', ?)").run(version);
  });
}

/** Open (creating if needed) the database at `file`. */
export function sqliteLibrary(file) {
  const { DatabaseSync } = sqlite();
  const source = jsonLibrary();
  const shipped = new Map(source.list({ words: [] }).map((e) => [e.id, e]));
  const db = new DatabaseSync(file);
  db.exec('PRAGMA busy_timeout = 5000');
  db.exec(SCHEMA);
  sync(db, source.categories, [...shipped.values()]);

  const parse = (row) => Object.freeze({ ...JSON.parse(row.data), origin: row.origin });
  const find = db.prepare('SELECT data, origin, position FROM examples WHERE id = ?');
  const write = (e, position, origin) => db.prepare('INSERT OR REPLACE INTO examples VALUES (?, ?, ?, ?, ?, ?, ?)')
    .run(e.id, position, e.category, e.use, searchText(e), JSON.stringify(e), origin);
  const get = (id) => {
    const row = find.get(String(id));
    return row && row.origin !== 'removed' ? parse(row) : null;
  };

  return {
    editable: true,
    categories: db.prepare('SELECT id, title FROM categories ORDER BY position').all().map((c) => ({ ...c })),
    get,
    list: ({ category, use, words }) => {
      const where = ["origin <> 'removed'"];
      const values = [];
      const add = (clause, value) => {
        where.push(clause);
        values.push(value);
      };
      if (category) add('category = ?', String(category));
      if (use) add('use = ?', String(use));
      for (const word of words) add('instr(search, ?) > 0', word);
      return db.prepare(`SELECT data, origin FROM examples WHERE ${where.join(' AND ')} ORDER BY position, id`).all(...values).map(parse);
    },
    removed: () => db.prepare("SELECT data, origin FROM examples WHERE origin = 'removed' ORDER BY position, id").all().map(parse),
    /** Add an example, or replace the one with the same id. */
    save: (e) => transaction(db, () => {
      const row = find.get(e.id);
      const position = row?.position ?? db.prepare('SELECT COALESCE(MAX(position), 0) + 1 AS next FROM examples').get().next;
      write(e, position, shipped.has(e.id) ? 'edited' : 'custom');
      return get(e.id);
    }),
    /** A shipped example is hidden (restore brings it back); a custom one is deleted. */
    remove: (id) => transaction(db, () => {
      const row = find.get(String(id));
      if (!row || row.origin === 'removed') return false;
      if (shipped.has(id)) db.prepare("UPDATE examples SET origin = 'removed' WHERE id = ?").run(id);
      else db.prepare('DELETE FROM examples WHERE id = ?').run(id);
      return true;
    }),
    /** Put a shipped example back as shipped, undoing an edit or a removal. */
    restore: (id) => transaction(db, () => {
      const original = shipped.get(String(id));
      if (!original) return null;
      write(original, [...shipped.keys()].indexOf(original.id), 'built-in');
      return get(original.id);
    }),
  };
}
