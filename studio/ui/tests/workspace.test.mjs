import assert from 'node:assert/strict';
import test from 'node:test';
import {arrangement, pages, place, restoreSide, movePage, dockAreas, dropZone, bridge} from '../src/lib/workspace.ts';

test('all six pages dock on either side without duplicating a live editor', () => {
  for(const name of pages) {
    let panes = {left:'Edit',right:null,active:'Edit'};
    for (const side of ['right','left','right']) {
      panes = place(panes,name,side);
      assert.equal(panes[side],name);
      assert.notEqual(panes.left,panes.right);
      assert.equal(panes.active,name);
    }
    const back = restoreSide(panes);
    assert.equal(back.right,null);
    assert.equal(back.left,name);
  }
  const panes=place({left:'Lyrics',right:'Deliver',active:'Deliver'},'Audio','right');
  assert.deepEqual(panes,{left:'Lyrics',right:'Audio',active:'Audio'});
});

test('saved positions validate every tab and preserve the original start-page indices', () => {
  const order=movePage([...pages],'Deliver',1);
  const saved=arrangement(JSON.stringify({order,placement:{Lyrics:'right',Unknown:'left',Edit:'top'}}));
  assert.deepEqual(saved,{order,placement:{Lyrics:'right'}});
  assert.equal(order[1],'Deliver');
  assert.equal(pages[1],'Edit');
  for(const raw of ['{',null,'{"order":["Edit","Edit"]}','{"order":[1,2,3,4,5,6]}']) assert.deepEqual(arrangement(raw).order,pages);
});

test('neutral drops do not replace a side and the water bridge breaks away', () => {
  const bounds=dockAreas({left:10,top:40,right:1010,bottom:600});
  assert.equal(dropZone(120,60,bounds),'left');
  assert.equal(dropZone(870,560,bounds),'right');
  assert.equal(dropZone(510,260,bounds),null);
  assert.equal(dropZone(90,650,bounds),null);
  assert.equal(bridge(41,0),'');
  assert.equal(bridge(0,-60),'');
  assert.equal(bridge(-44,-19),'');
  assert.match(bridge(0,-59),/^M/);
  assert.equal(bridge(0,0),'');
  assert.equal(bridge(10,90),'');
  for(const [x,y] of [[0,-34],[5,-27],[-31,-41]]) {
    assert.match(bridge(x,y),/^M.*C.*S.*Z$/);
    assert.doesNotMatch(bridge(x,y),/NaN|Infinity/);
  }
});

test('hints and hit zones follow panel widths, including a closed side', () => {
  const area={left:4,top:48,right:1204,bottom:590};
  const zones=dockAreas(area,{...area,right:289});
  assert.equal(dropZone(289,400,zones),'left');
  assert.equal(dropZone(290,400,zones),null);
  assert.equal(dropZone(1000,200,zones),'right');
  assert.equal(dropZone(1205,200,zones),null);
  assert.equal(dropZone(1040,40,zones),null);
});
