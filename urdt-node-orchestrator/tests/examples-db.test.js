// The SQLite library must answer exactly as the JSON files do.
import test from 'node:test';
import assert from 'node:assert/strict';
import { mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { jsonLibrary } from '../src/examples/json.js';
import { sqliteLibrary } from '../src/examples/sqlite.js';

const skip = process.getBuiltinModule?.('node:sqlite') ? false : 'node:sqlite is not in this Node';

test('the SQLite library matches the JSON files', { skip }, (t) => {
  const dir = mkdtempSync(path.join(tmpdir(), 'urdt-db-'));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  const file = path.join(dir, 'examples.db');
  const json = jsonLibrary();
  const db = sqliteLibrary(file);
  const plain = (e) => {
    const { origin, ...rest } = e;
    return rest;
  };
  assert.deepEqual(db.categories, json.categories);
  const queries = [
    { words: [] },
    { category: 'logs', words: [] },
    { use: 'split', words: [] },
    { category: 'unicode', use: 'find', words: [] },
    { words: ['iso', 'date'] },
    { words: ['100%'] },
    { words: ["' or 1=1 --"] },
    { category: "x' OR '1'='1", words: [] },
  ];
  for (const query of queries) assert.deepEqual(db.list(query).map(plain), json.list(query), JSON.stringify(query));
  assert.deepEqual(plain(db.get('date-iso')), json.get('date-iso'));
  assert.equal(db.get('nope'), null);
});

test('changes persist, and shipped examples can be restored', { skip }, (t) => {
  const dir = mkdtempSync(path.join(tmpdir(), 'urdt-db-'));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  const file = path.join(dir, 'examples.db');
  let db = sqliteLibrary(file);
  const shipped = db.get('date-iso');
  db.save({ ...shipped, title: 'Mine now' });
  db.save({ ...shipped, id: 'my-own' });
  assert.equal(db.remove('date-us'), true);
  assert.equal(db.remove('date-us'), false);

  db = sqliteLibrary(file); // reopened, as after a restart
  assert.equal(db.get('date-iso').title, 'Mine now');
  assert.equal(db.get('date-iso').origin, 'edited');
  assert.equal(db.get('my-own').origin, 'custom');
  assert.equal(db.get('date-us'), null);
  assert.deepEqual(db.removed().map((e) => e.id), ['date-us']);

  assert.equal(db.restore('date-iso').title, shipped.title);
  assert.equal(db.restore('date-us').origin, 'built-in');
  assert.equal(db.restore('my-own'), null);
  assert.equal(db.remove('my-own'), true);
  assert.equal(db.list({ words: [] }).length, jsonLibrary().list({ words: [] }).length);
});
