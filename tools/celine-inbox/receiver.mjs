// Optional server component. Never ship a service credential in the desktop client.
import { randomBytes } from 'node:crypto';
import { createServer } from 'node:http';
import { writeFile, mkdir } from 'node:fs/promises';
import { isAbsolute, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

function valid(data) {
  return data && Object.keys(data).sort().join() === 'category,context,note,version'
    && typeof data.version === 'string' && /^\d{1,4}\.\d{1,4}\.\d{1,4}$/.test(data.version)
    && ['Harmful response','Unintended edit','Privacy concern','Other safety concern'].includes(data.category)
    && ['Reply','Draft','Preview','Kept draft','Error'].includes(data.context)
    && typeof data.note === 'string' && [...data.note].length <= 1200 && !/[\x00-\x08\x0b-\x1f\x7f]/.test(data.note);
}

export function receiver(folder) {
  return createServer({requestTimeout: 10000, headersTimeout: 5000}, async (req, res) => {
    const finish = (status, body = '') => res.writeHead(status, {'Content-Type':'text/plain', 'Cache-Control':'no-store'}).end(body);
    if (req.url !== '/v1/celine-reports' || req.method !== 'POST') return finish(404);
    if (req.headers['content-type'] !== 'application/json') return finish(415);
    if (!(Number(req.headers['content-length']) <= 8192)) return finish(413);
    let report;
    try {
      let input = '';
      req.setEncoding('utf8');
      for await (const part of req) input += part;
      report = JSON.parse(input);
      if (!valid(report)) return finish(400);
    } catch { return finish(400); }
    const id = randomBytes(16).toString('hex');
    try {
      await writeFile(join(folder, id+'.json'), JSON.stringify(report), {mode:0o600, flag:'wx', flush:true});
      return finish(201, id);
    } catch { return finish(503); }
  });
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const folder = process.env.CELINE_INBOX;
  if (!folder || !isAbsolute(folder)) throw new Error('Set CELINE_INBOX to a private absolute directory outside the web root.');
  await mkdir(folder, {mode:0o700, recursive:true});
  receiver(folder).listen(8096, '127.0.0.1');
}
