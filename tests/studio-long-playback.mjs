// Disposable 24 fps H.264 with 90+ seconds of media, or three 48 s 1080p files.
import assert from 'node:assert/strict';
import { execFile } from 'node:child_process';
import { promisify } from 'node:util';
import { setTimeout as delay } from 'node:timers/promises';

const run = promisify(execFile);
async function processTreeMemory(pid) {
  assert.ok(Number.isSafeInteger(pid) && pid > 0);
  const { stdout } = await run('pwsh', ['-NoProfile','-Command', `
    $studioProcesses = Get-CimInstance Win32_Process
    $studioPending = [System.Collections.Generic.Queue[int]]::new()
    $studioPending.Enqueue(${pid})
    $studioSum = [long]0
    $studioCount = 0
    $privateByName = @{}
    while ($studioPending.Count -gt 0) {
      $studioId = $studioPending.Dequeue()
      $studioProcess = Get-Process -Id $studioId -ErrorAction SilentlyContinue
      if ($studioProcess) {
        $studioSum += $studioProcess.PrivateMemorySize64
        $privateByName[$studioProcess.ProcessName] += [long]$studioProcess.PrivateMemorySize64
        $studioCount += 1
        $studioProcesses | Where-Object ParentProcessId -EQ $studioId | ForEach-Object {
          $studioPending.Enqueue($_.ProcessId)
        }
      }
    }
    @{private_bytes=$studioSum; count=$studioCount; names=$privateByName} | ConvertTo-Json -Compress
  `]);
  const memory = JSON.parse(stdout);
  assert.ok(memory.count >= 2, JSON.stringify(memory));
  return memory;
}

export async function checkLongPlayback({ evaluate, wait, cdp, studioPid }) {
  const multi = process.env.ENVY_QA_FIXTURE?.endsWith('multi037.json');
  const samplesNeeded = multi ? 12 : 6;
  const snapshot = 'window.exactStats';
  await evaluate(`(() => {
    const api=window.__TAURI_INTERNALS__;
    const q=window.exactStats={seconds:0,total:0,dropped:0,stills:0};
    const handler=api.transformCallback(({payload:p})=>{
      if(p.error) {q.error=p.error; return;}
      if(p.run_id===null) {q.stills++; return;}
      if(q.total) q.dropped+=Math.max(0,Math.round((p.at-q.seconds)*24)-1);
      q.seconds=p.at;
      q.total++;
    });
    return api.invoke('plugin:event|listen',{event:'frame',target:{kind:'Any'},handler});
  })()`);
  await wait("!!document.querySelector('.monitor img.live:not(.hidden)')?.naturalWidth", 200);
  await evaluate("document.querySelector('button[aria-label=Play]').click()");
  await wait("window.exactStats.seconds > 5 && document.querySelector('.monitor img.live')?.src.includes('/stream?t=')", 250);
  await cdp('HeapProfiler.collectGarbage');
  // Verify the visible surface itself. Backend timestamps can advance
  // even if a decoded image is stuck on an old frame.
  const readSurface = () => evaluate(`(() => {
    const surface=document.querySelector('.monitor canvas.playback');
    if(!surface?.clientWidth || !surface.clientHeight || document.querySelector('.monitor img.live')?.clientWidth) return null;
    const sample=document.createElement('canvas');
    sample.width=32;
    sample.height=18;
    sample.getContext('2d').drawImage(surface,0,0,32,18);
    return sample.toDataURL();
  })()`);
  const thumbnails = new Set([await readSurface()]);
  assert.ok(!thumbnails.has(null),'No visible playback canvas');
  const initialFrame = await evaluate(snapshot);
  const initialMemory = await processTreeMemory(studioPid);
  const initialHeap = await cdp('Runtime.getHeapUsage');
  const samples = [initialFrame];
  console.log(initialFrame,initialMemory);
  for (let i = 0; i < samplesNeeded; i++) {
    await delay(10000);
    const next = await evaluate(snapshot);
    const before = samples.at(-1);
    assert.equal(next.error, undefined);
    assert.ok(next && next.seconds - before.seconds >= 8, JSON.stringify({before,next}));
    const pixels = await readSurface();
    assert.ok(pixels,'No visible playback canvas');
    thumbnails.add(pixels);
    samples.push(next);
    if(i%3===2) console.log(next,await processTreeMemory(studioPid));
  }
  const last = samples.at(-1);
  if (multi) assert.ok(thumbnails.size >= 10,'The motion fixture stopped updating');
  if (multi) assert.ok(last.seconds > 96, 'Did not reach source three');
  const frames = last.total - initialFrame.total;
  const dropped = last.dropped - initialFrame.dropped;
  assert.ok(frames >= samplesNeeded * 217 && dropped <= frames * 0.05, JSON.stringify(samples));
  await cdp('HeapProfiler.collectGarbage');
  const endHeap = await cdp('Runtime.getHeapUsage');
  const endMemory = await processTreeMemory(studioPid);
  assert.ok(endHeap.usedSize - initialHeap.usedSize < 8 * 1024 ** 2,
    JSON.stringify({initialHeap,endHeap}));
  const playbackGrowth=endMemory.private_bytes - initialMemory.private_bytes;
  await evaluate("document.querySelector('button[aria-label=Pause]').click()");
  await wait("!!document.querySelector('button[aria-label=Play]')");
  // Force a session change before opening the same recent project again.
  const reopen = async () => {
    const menu = "document.querySelector('.filemenu > button')";
    await evaluate(menu + '.click()');
    await wait("!!document.querySelector('.filemenu .menu')");
    await evaluate("document.querySelector('.filemenu [role=menuitem]').click()");
    await wait("document.querySelector('.title')?.textContent.trim() === 'New project'");
    assert.equal(await evaluate("document.querySelectorAll('.monitor img.live, .monitor .error').length"),0);
    assert.equal(await evaluate("document.querySelector('.monitor button.play').disabled"),true);
    await evaluate(menu + '.click()');
    const stills = await evaluate('window.exactStats.stills');
    const name = multi ? 'multi037.json' : 'long-playback.json';
    const recent = "document.querySelector('.filemenu button[title$=\""+name+"\"]')";
    await wait('!!' + recent);
    await evaluate(recent + '.click()');
    await wait('window.exactStats.stills > '+stills);
    await wait("document.querySelector('.title')?.textContent.trim() === 'Audio QA' && !!document.querySelector('.monitor img.live:not(.hidden)')?.naturalWidth");
  };
  await reopen();
  await delay(1500);
  await cdp('HeapProfiler.collectGarbage');
  const reloaded = await processTreeMemory(studioPid);
  const warmHeap = await cdp('Runtime.getHeapUsage');
  for (let i=0; i<10; i++) await reopen();
  await delay(1500);
  await cdp('HeapProfiler.collectGarbage');
  const finalMemory = await processTreeMemory(studioPid);
  const finalHeap = await cdp('Runtime.getHeapUsage');
  const reopenGrowth = finalMemory.private_bytes - reloaded.private_bytes;
  const reopenHeap = finalHeap.usedSize - warmHeap.usedSize;
  assert.ok(reopenGrowth < 96 * 1024 ** 2 && reopenHeap < 8 * 1024 ** 2, JSON.stringify({reopenGrowth,reopenHeap}));
  assert.ok(playbackGrowth < 96 * 1024 ** 2, JSON.stringify({initialMemory,endMemory,reopenGrowth,reopenHeap}));
  return {
    reopenGrowth, reopenHeap,
    seconds: last.seconds - initialFrame.seconds,
    published: frames, dropped, distinctPictures: thumbnails.size,
    webview_retained_bytes: endHeap.usedSize - initialHeap.usedSize,
    process_tree_private_growth: endMemory.private_bytes - initialMemory.private_bytes,
    process_tree_count: endMemory.count,
  };
}
