// 在 osascript 里常驻运行，替播放器和 Apple Music 对话。
// 每行收一条 JSON 命令，每行回一条 JSON 结果。
ObjC.import('Foundation');
const music = Application('Music');
const input = $.NSFileHandle.fileHandleWithStandardInput;
const output = $.NSFileHandle.fileHandleWithStandardOutput;

const playlist = id => music.playlists.whose({ persistentID: id })[0];
const quote = text => JSON.stringify(String(text));

// 封面原图只能通过 AppleScript 取到
function saveArt(track, path) {
  const source = `tell application "Music" to get raw data of artwork 1 of ${track}`;
  const result = $.NSAppleScript.alloc.initWithSource(source).executeAndReturnError(Ref());
  if (!result || result.isNil() || Number(result.data.length) < 100) return false;
  return Boolean(result.data.writeToFileAtomically(path, true));
}

const commands = {
  lists() {
    const all = music.playlists;
    const [ids, names, kinds, special] = [all.persistentID(), all.name(), all.class(), all.specialKind()];
    // 只要用户自己的和订阅的歌单，不要“资料库”之类的系统列表和文件夹
    return ids.map((id, i) => ({ id, name: names[i], kind: kinds[i], special: special[i] }))
      .filter(p => p.special === 'none' && p.kind !== 'folderPlaylist')
      .map(p => ({ id: p.id, name: p.name }));
  },
  tracks({ id }) {
    const t = playlist(id).tracks;
    if (t.length === 0) return { db: [], title: [], artist: [], album: [], seconds: [], liked: [] };
    return { db: t.databaseID(), title: t.name(), artist: t.artist(), album: t.album(), seconds: t.duration(), liked: t.favorited() };
  },
  state() {
    if (!music.running()) return { state: 'closed' };
    const state = music.playerState();
    if (state === 'stopped') return { state };
    const t = music.currentTrack;
    const result = {
      state, position: music.playerPosition(), db: t.databaseID(), title: t.name(), artist: t.artist(),
      album: t.album(), seconds: t.duration(), liked: t.favorited(), playlist: null, index: 0,
      repeat: music.songRepeat(), shuffle: music.shuffleEnabled(),
    };
    // 电台或直接从 Apple Music 播放时没有歌单，读取会报错
    try { result.playlist = music.currentPlaylist.persistentID(); result.index = t.index(); } catch (e) {}
    return result;
  },
  play({ id, index }) { playlist(id).tracks[index].play(); },
  resume() { music.play(); },
  pause() { music.pause(); },
  next() { music.nextTrack(); },
  previous() { music.previousTrack(); },
  seek({ seconds }) { music.playerPosition = seconds; },
  like({ id, index, liked }) { playlist(id).tracks[index].favorited = liked; },
  likeCurrent({ liked }) { music.currentTrack.favorited = liked; },
  art({ id, index, path, db }) {
    // 排队时可能已经换歌了，别把别人的封面存错
    if (id === null && music.currentTrack.databaseID() !== db) return false;
    return saveArt(id === null ? 'current track' : `track ${index + 1} of (first playlist whose persistent ID is ${quote(id)})`, path);
  },
};

let pending = '';
while (true) {
  const data = input.availableData;
  if (Number(data.length) === 0) break; // 播放器退出了
  pending += $.NSString.alloc.initWithDataEncoding(data, $.NSUTF8StringEncoding).js;
  const lines = pending.split('\n');
  pending = lines.pop();
  for (const line of lines) {
    let reply;
    try {
      const { name, args } = JSON.parse(line);
      const value = commands[name](args || {});
      reply = { ok: value === undefined ? null : value };
    } catch (e) {
      reply = { error: String(e.message || e), code: e.errorNumber || 0 };
    }
    output.writeData($(JSON.stringify(reply) + '\n').dataUsingEncoding($.NSUTF8StringEncoding));
  }
}
