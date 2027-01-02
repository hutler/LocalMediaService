// Run with node --test tests/tracks.cjs. Exercise the same module hooks as the player.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');

test('audio choices follow the film or series, independent of track order', () => {
  const storage = new Map();
  const element = () => ({
    setAttribute() {}, appendChild() {}, addEventListener() {},
    parentNode: { insertBefore() {} }
  });
  const audio = element();
  const context = vm.createContext({
    document: { createElement: element }, player: element(), v: element(),
    $: id => id === 'initialAudio' ? audio : element(),
    modules: [],onMedia() {},
    localStorage: {
      getItem: key => storage.get(key) || null,
      setItem: (key, value) => storage.set(key, value),
      removeItem: key => storage.delete(key)
    },
    emit(event, data) {
      if (event === 'defaultTracks') data.audio = 'rus';
    }
  });
  for (const name of ['Series', 'Tracks']) {
    const path = require.resolve('../Modules/' + name + '.js');
    vm.runInContext(fs.readFileSync(path, 'utf8'), context, {filename: path});
  }
  const tracks = context.modules.find(m => m.waitForTracks);
  function play(name, languages, choice = 0) {
    context.file = 'Films/' + name;
    audio.choice = choice;
    tracks.startOptions();
    tracks.open();
    tracks.metadata({sound: languages.map((language, id) => ({language, id})), subs: []});
    const opts = {query: ''};
    tracks.prepare(opts);
    tracks.close();
    return opts.query;
  }
  const order = ['rus', 'eng'];
  assert.equal(play('Arrival.mkv', order, 2), '&audio=1');
  assert.equal(play('Interstellar.mkv', order), '&audio=0');
  assert.equal(play('01 - Начало.mp4', order), '&audio=0');
  assert.equal(play('Arrival.mkv', order), '&audio=1');
  assert.equal(play('01 - Начало.mp4', order, 2), '&audio=1');
  assert.equal(play('02 - Финал.mp4', ['eng', 'rus']), '&audio=0');
  assert.equal(play('Show.S01E01.mp4', order, 2), '&audio=1');
  assert.equal(play('Show.S01E02.mp4', ['eng', 'rus']), '&audio=0');
});
