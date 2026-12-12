// Run on a disposable moving 720p H.264 project with at least 90s of media.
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
    while ($studioPending.Count -gt 0) {
      $studioId = $studioPending.Dequeue()
      $studioProcess = Get-Process -Id $studioId -ErrorAction SilentlyContinue
      if ($studioProcess) {
        $studioSum += $studioProcess.PrivateMemorySize64
        $studioCount += 1
        $studioProcesses | Where-Object ParentProcessId -EQ $studioId | ForEach-Object {
          $studioPending.Enqueue($_.ProcessId)
        }
      }
    }
    @{private_bytes=$studioSum; count=$studioCount} | ConvertTo-Json -Compress
  `]);
  const memory = JSON.parse(stdout);
  assert.ok(memory.count >= 2, JSON.stringify(memory));
  return memory;
}

export async function checkLongPlayback({ evaluate, wait, cdp, studioPid }) {
  const active = "document.querySelector('.monitor video.native.on')";
  const snapshot = `(() => {
    const v = ${active};
    if (!v || v.paused) return null;
    const q = v.getVideoPlaybackQuality();
    return {seconds:v.currentTime,total:q.totalVideoFrames,dropped:q.droppedVideoFrames};
  })()`;
  await wait("!!document.querySelector('.monitor img.live:not(.hidden)')?.naturalWidth", 200);
  await evaluate("document.querySelector('button[aria-label=Play]').click()");
  await wait(`${active}?.currentTime > 5`, 250);
  await cdp('HeapProfiler.collectGarbage');
  const initialFrame = await evaluate(snapshot);
  const initialMemory = await processTreeMemory(studioPid);
  const initialHeap = await cdp('Runtime.getHeapUsage');
  const samples = [initialFrame];
  for (let i = 0; i < 6; i++) {
    await delay(10000);
    const next = await evaluate(snapshot);
    const before = samples.at(-1);
    assert.ok(next && next.seconds - before.seconds >= 8, JSON.stringify({before,next}));
    samples.push(next);
  }
  const last = samples.at(-1);
  const frames = last.total - initialFrame.total;
  const dropped = last.dropped - initialFrame.dropped;
  assert.ok(frames >= 1300 && dropped <= frames * 0.05, JSON.stringify(samples));
  await cdp('HeapProfiler.collectGarbage');
  const endHeap = await cdp('Runtime.getHeapUsage');
  const endMemory = await processTreeMemory(studioPid);
  assert.ok(endHeap.usedSize - initialHeap.usedSize < 8 * 1024 ** 2,
    JSON.stringify({initialHeap,endHeap}));
  assert.ok(endMemory.private_bytes - initialMemory.private_bytes < 96 * 1024 ** 2,
    JSON.stringify({initialMemory,endMemory}));
  await evaluate("document.querySelector('button[aria-label=Pause]').click()");
  await wait(`!${active} || ${active}.paused`);
  // Force a session change before opening the same recent project again.
  const reopen = async () => {
    const menu = "document.querySelector('.filemenu > button')";
    await evaluate(menu + '.click()');
    await wait("!!document.querySelector('.filemenu .menu')");
    await evaluate("document.querySelector('.filemenu [role=menuitem]').click()");
    await wait("document.querySelector('.title')?.textContent.trim() === 'New project'");
    assert.equal(await evaluate("document.querySelectorAll('.monitor video[src]').length"), 0, 'Blank project retained old video sources');
    await evaluate(menu + '.click()');
    const recent = "document.querySelector('.filemenu button[title$=\"long-playback.json\"]')";
    await wait('!!' + recent);
    await evaluate(recent + '.click()');
    await wait("document.querySelector('.title')?.textContent.trim() === 'Audio QA' && !!document.querySelector('.monitor video[src]') && !!document.querySelector('.monitor img.live:not(.hidden)')?.naturalWidth");
  };
  await reopen();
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
  return {
    reopenGrowth, reopenHeap,
    seconds: last.seconds - initialFrame.seconds,
    decoded: frames, dropped,
    webview_retained_bytes: endHeap.usedSize - initialHeap.usedSize,
    process_tree_private_growth: endMemory.private_bytes - initialMemory.private_bytes,
    process_tree_count: endMemory.count,
  };
}
