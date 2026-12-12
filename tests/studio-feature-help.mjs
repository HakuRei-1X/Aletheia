// Run inside Studio's Windows WebView on a disposable project with a video,
// an attached main song, one audio track and a caption.
export async function exerciseGuidance(names) {
  const pause = ms => new Promise(resolve=>setTimeout(resolve,ms));
  const q = s => document.querySelector(s);
  async function until(check,name) {
    for(let i=0; i<220; i++) {
      if(check()) return;
      await pause(25);
    }
    throw Error('Timed out at '+name);
  }
  const results=[];
  for (const name of names) {
    if (!q('aside.celine')) q('button.celine-toggle').click();
    await until(()=>q('aside.celine'), name);
    q('.celine .gear[aria-pressed=true]')?.click();
    await until(()=>q('#ask') && !q('#ask').disabled && !q('.chips button:disabled'),name);
    const input=q('#ask');
    const request='Show me where '+name+' is';
    const target = await window.__TAURI_INTERNALS__.invoke('celine',{request,history:[],playhead:0,selectedClip:null,selectedAudio:null});
    if (target.action || target.drafts.length) throw Error('Non-guidance response for '+name);
    input.value=request;
    input.dispatchEvent(new Event('input',{bubbles:true}));
    await pause(5);
    input.form.requestSubmit();
    await until(()=> !!q('.celine-spotlight'),name);
    await until(()=> !q('.chips button:disabled'),name);
    await pause(20);
    const el=q('.celine-spotlight');
    const r=el?.getBoundingClientRect();
    const visible = !!r && r.width>0 && r.height>0 && r.top<innerHeight && r.bottom>0 && r.left<innerWidth && r.right>0;
    const label=el?.getAttribute('aria-label') || el?.textContent.trim().replace(/\s+/g,' ').slice(0,65);
    const own=Array.from(el?.childNodes ?? []).filter(n=>n.nodeType===3).map(n=>n.textContent).join(' ').trim();
    const primary=el?.querySelector(':scope > .name, :scope > span:not(.check,.val,.num)')?.textContent;
    const labels=[label,own,primary,el?.title].filter(Boolean);
    results.push({name,control:target.spotlight?.control,area:target.spotlight?.area,labels,element:el?.tagName,label,visible,
      section:el?.closest('details')?.querySelector('summary')?.textContent?.trim(), reply:target.reply});
    el?.classList.remove('celine-spotlight');
    if(q('.palette') || q('.filemenu .menu') || q('.toolsmenu .menu') || q('[role=dialog]')){
      const root=q('.palette input') || q('[role=dialog]') || document.body;
      root.dispatchEvent(new KeyboardEvent('keydown',{key:'Escape',bubbles:true}));
      await pause(25);
    }
  }
  return results;
}

// These are the controls expected with the seeded media, independent of
// the reply's target. Keep duplicate names for features sharing a control.
export function verifyGuidance(rows) {
  const targets = [
    'New project','Open','Open','Save','Save as','Import media','Import audio','Replace main song','Add image','Import lyrics (.srt)',
    'Save lyrics (.srt)','Autosaves','Medal clips','Undo','Redo','Split at playhead','Select visible','Preferences','Search actions','Inspector',
    'Show media pool on the Edit page','Focus viewer','Fullscreen','Lite preview','Ambient background animation','Reduce interface motion','Play','Go to start','Go to end','Back one second',
    'Forward one second','Playhead timecode','Playhead timecode','Media','Edit','Audio','Lyrics','Look','Deliver','Fit timeline',
    'Timeline','Snap','Follow','Track settings','Join with the next clip','Close gaps','Add cinematic bars','Detect beats','Video track height','Show video',
    'Mute video','Show audio','Mute audio','Show captions','Lock captions','Show images','Show adjustment layers','Playhead timecode','Preview settings','Reset caption position',
    'Timeline start','Speed','Fade in','Source in','Timed speed','Add range at playhead','Delete','Song volume','Music ducking','Project audio mix',
    'Generate with Whisper','Shift (s)','Shading & foreground','Filter','Caption presets','Font size','Layout & position','Background','Outline','Shadow size',
    'Timed lyrics','Customize this line','Animation','Saturation','Vignette','Zoom','Posterize','Adjustment layers','Motion blur','Chroma key & matte',
    'Gameplay mask','Image overlays','Cinematic bars','Add to render queue','Output sizes','Use hardware encoding when available','Render queue','Interface scale','Accent colour','Open on page',
    'Start with preview audio muted','Arrow-key step','Model','Language','Caption style','Autosave every','Model','Picture looks','Neon edges','Impacts',
    'Velocity ramp at playhead','Cut on every beat','Text effects','Ask Céline','Ask Céline','Ask Céline','Ask Céline','Portrait 9:16','Keyboard shortcuts',
  ];
  const normalize = text => text.toLowerCase().replace(/[^\p{L}\p{N}]+/gu,' ').trim();
  if (rows.length !== targets.length || new Set(rows.map(row=>row.name)).size !== targets.length) throw Error('Incomplete Classic help inventory');
  const failures = rows.flatMap((row,index) => {
    const expected=normalize(targets[index]);
    const ok=row.labels.some(text=>normalize(text)===expected ||
      (row.element==='CANVAS' && normalize(text).startsWith('timeline ')));
    if (!row.visible || !ok || !row.control || ['SECTION','ASIDE'].includes(row.element)) {
      return [[row.name,targets[index],row.element,row.labels]];
    }
    return [];
  });
  if (failures.length) throw Error(JSON.stringify(failures));
  return rows.length;
}
