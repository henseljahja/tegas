/** What must live through the redirect to the provider: the file, the request
 * and a private key that cannot be read out. Deleted when the login is back. */
export interface Waiting {
  sealed: Uint8Array;
  name: string;
  pending: string;
  key: CryptoKey;
  issuer: string;
  redirect: string;
  reject: boolean;
  saved: number;
}

/** A login that did not come back is forgotten after this time. */
const TOO_OLD = 60 * 60 * 1000;

async function withStore<T>(run: (store: IDBObjectStore) => IDBRequest<T>): Promise<T> {
  const database = await new Promise<IDBDatabase>((resolve, reject) => {
    const open = indexedDB.open("tegas", 1);
    open.onupgradeneeded = () => open.result.createObjectStore("waiting");
    open.onsuccess = () => resolve(open.result);
    open.onerror = () => reject(open.error);
  });
  try {
    return await new Promise<T>((resolve, reject) => {
      const transaction = database.transaction("waiting", "readwrite");
      const request = run(transaction.objectStore("waiting"));
      transaction.oncomplete = () => resolve(request.result);
      transaction.onabort = transaction.onerror = () => reject(transaction.error);
    });
  } finally {
    database.close();
  }
}

export async function put(state: string, waiting: Waiting): Promise<void> {
  await withStore((store) => store.put(waiting, state));
}

/** Gives the record and deletes it. */
export async function take(state: string): Promise<Waiting | undefined> {
  const found = await withStore((store) => store.get(state) as IDBRequest<Waiting | undefined>);
  await withStore((store) => store.delete(state));
  return found;
}

export async function forgetOld(now = Date.now()): Promise<void> {
  const keys = await withStore((store) => store.getAllKeys());
  for (const key of keys) {
    const found = await withStore((store) => store.get(key) as IDBRequest<Waiting | undefined>);
    if (!found || now - found.saved > TOO_OLD) await withStore((store) => store.delete(key));
  }
}
