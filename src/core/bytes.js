export function toBase64(bytes) {
  if (typeof Buffer !== 'undefined') return Buffer.from(bytes.buffer, bytes.byteOffset, bytes.byteLength).toString('base64');
  let binary = '';
  const chunk = 0x8000;
  for (let i = 0; i < bytes.length; i += chunk) {
    binary += String.fromCharCode.apply(null, bytes.subarray(i, i + chunk));
  }
  return btoa(binary);
}

export function dataUrl(mime, bytes) {
  return `data:${mime || 'application/octet-stream'};base64,${toBase64(bytes)}`;
}

export async function inflateRaw(bytes) {
  if (typeof DecompressionStream !== 'function') {
    throw new Error('Браузер не умеет распаковывать EPUB: нет DecompressionStream');
  }
  const stream = new Blob([bytes]).stream().pipeThrough(new DecompressionStream('deflate-raw'));
  return new Uint8Array(await new Response(stream).arrayBuffer());
}
