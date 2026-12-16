// IndexedDB wrapper: books, reading progress, bookmarks and a small meta store.

const DB_NAME = 'minireader';
const DB_VERSION = 1;
let dbPromise = null;

export function openDb() {
  if (!dbPromise) {
    dbPromise = new Promise((resolve, reject) => {
      const req = indexedDB.open(DB_NAME, DB_VERSION);
      req.onupgradeneeded = () => {
        const db = req.result;
        if (!db.objectStoreNames.contains('books')) db.createObjectStore('books', { keyPath: 'id' });
        if (!db.objectStoreNames.contains('progress')) db.createObjectStore('progress', { keyPath: 'bookId' });
        if (!db.objectStoreNames.contains('bookmarks')) {
          const bookmarks = db.createObjectStore('bookmarks', { keyPath: 'id' });
          bookmarks.createIndex('byBook', 'bookId', { unique: false });
        }
        if (!db.objectStoreNames.contains('meta')) db.createObjectStore('meta', { keyPath: 'key' });
      };
      req.onsuccess = () => resolve(req.result);
      req.onerror = () => reject(req.error || new Error('Не удалось открыть хранилище браузера'));
      req.onblocked = () => reject(new Error('Хранилище занято другой вкладкой — закройте её и обновите страницу'));
    });
  }
  return dbPromise;
}

function requestPromise(req) {
  return new Promise((resolve, reject) => {
    req.onsuccess = () => resolve(req.result);
    req.onerror = () => reject(req.error || new Error('Ошибка чтения хранилища'));
  });
}

function donePromise(tx) {
  return new Promise((resolve, reject) => {
    tx.oncomplete = () => resolve();
    tx.onerror = () => reject(tx.error || new Error('Ошибка записи в хранилище'));
    tx.onabort = () => reject(tx.error || new Error('Запись в хранилище отменена'));
  });
}

export async function dbGet(store, key) {
  const db = await openDb();
  return requestPromise(db.transaction(store, 'readonly').objectStore(store).get(key));
}

export async function dbGetAll(store) {
  const db = await openDb();
  return requestPromise(db.transaction(store, 'readonly').objectStore(store).getAll());
}

export async function dbGetAllByIndex(store, indexName, key) {
  const db = await openDb();
  return requestPromise(db.transaction(store, 'readonly').objectStore(store).index(indexName).getAll(key));
}

export async function dbPut(store, value) {
  const db = await openDb();
  const tx = db.transaction(store, 'readwrite');
  tx.objectStore(store).put(value);
  await donePromise(tx);
}

export async function dbDelete(store, key) {
  const db = await openDb();
  const tx = db.transaction(store, 'readwrite');
  tx.objectStore(store).delete(key);
  await donePromise(tx);
}
