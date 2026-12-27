// 在 osascript 里常驻运行，替播放器和 Apple Music 对话。
// 每行收一条 JSON 命令，每行回一条 JSON 结果。
ObjC.import('Foundation');
const music = Application('Music');
const input = $.NSFileHandle.fileHandleWithStandardInput;
const output = $.NSFileHandle.fileHandleWithStandardOutput;

const playlist = id => music.playlists.whose({ persistentID: id })[0];
const quote = text => JSON.stringify(String(text));

const same = (a, b) => a.length === b.length && a.every((x, i) => x === b[i]);

// 编号、歌名等要分几次读。读的途中歌单可能正在同步，前后编号不一致就重读，免得张冠李戴
function steady(ids, read) {
  for (let i = 0; i < 4; i++) {
    const before = ids();
    const value = read(before);
    if (Object.values(value).every(column => column.length === before.length) && same(before, ids())) return value;
  }
  throw new Error('内容一直在变，稍后再读');
}

// 歌单变动后序号会错位，所以用编号核对，对不上就按编号重新找
function locate({ id, index, db }) {
  const tracks = playlist(id).tracks;
  try { if (tracks[index].databaseID() === db) return index; } catch (e) {}
  const found = tracks.databaseID().indexOf(db);
  if (found < 0) throw new Error('这首歌已经不在歌单里');
  return found;
}

function currentTrack() {
  const t = music.currentTrack;
  try {
    const p = t.properties(); // 一次读完，不会读到一半换歌
    if (p.databaseID !== undefined && p.name !== undefined) return p;
  } catch (e) {}
  const db = t.databaseID();
  const p = { databaseID: db, name: t.name(), artist: t.artist(), album: t.album(), duration: t.duration(), favorited: t.favorited(), index: 0 };
  if (t.databaseID() !== db) throw new Error('正在换歌');
  return p;
}

// 封面原图只能通过 AppleScript 取到。`valid` 在存盘前再确认一次没有拿错
function saveArt(track, path, valid) {
  const source = `tell application "Music" to get raw data of artwork 1 of ${track}`;
  const result = $.NSAppleScript.alloc.initWithSource(source).executeAndReturnError(Ref());
  if (!result || result.isNil() || Number(result.data.length) < 100 || !valid()) return false;
  return Boolean(result.data.writeToFileAtomically(path, true));
}

function lists() {
  const all = music.playlists;
  const read = steady(() => all.persistentID(), ids => ({ ids, names: all.name(), kinds: all.class(), special: all.specialKind() }));
  // 只要用户自己的和订阅的歌单，不要“资料库”之类的系统列表和文件夹
  return read.ids.map((id, i) => ({ id, name: read.names[i], kind: read.kinds[i], special: read.special[i] }))
    .filter(p => p.special === 'none' && p.kind !== 'folderPlaylist')
    .map(p => ({ id: p.id, name: p.name }));
}

const commands = {
  // 每个歌单现在有哪些歌，只有编号，很快，用来发现变动
  digest() {
    return lists().map(p => ({ ...p, db: playlist(p.id).tracks.databaseID() }));
  },
  tracks({ id }) {
    const t = playlist(id).tracks;
    return steady(() => t.databaseID(), db => db.length === 0
      ? { db, title: [], artist: [], album: [], seconds: [], liked: [] }
      : { db, title: t.name(), artist: t.artist(), album: t.album(), seconds: t.duration(), liked: t.favorited() });
  },
  state() {
    if (!music.running()) return { state: 'closed' };
    const state = music.playerState();
    if (state === 'stopped') return { state };
    const t = currentTrack();
    const result = {
      state, position: music.playerPosition(), db: t.databaseID, title: t.name, artist: t.artist,
      album: t.album, seconds: t.duration, liked: t.favorited, playlist: null, index: 0,
      repeat: music.songRepeat(), shuffle: music.shuffleEnabled(),
    };
    // 电台或直接从 Apple Music 播放时没有歌单，读取会报错
    try { result.playlist = music.currentPlaylist.persistentID(); result.index = t.index; } catch (e) {}
    // 位置和歌单是后读的，期间换了歌就作废
    if (music.currentTrack.databaseID() !== result.db) throw new Error('正在换歌');
    return result;
  },
  play(args) { playlist(args.id).tracks[locate(args)].play(); },
  resume() { music.play(); },
  pause() { music.pause(); },
  next() { music.nextTrack(); },
  previous() { music.previousTrack(); },
  seek({ seconds }) { music.playerPosition = seconds; },
  like(args) { playlist(args.id).tracks[locate(args)].favorited = args.liked; },
  likeCurrent({ db, liked }) { if (music.currentTrack.databaseID() === db) music.currentTrack.favorited = liked; },
  art({ id, index, path, db }) {
    if (id === null) {
      // 排队时可能已经换歌了，别把别人的封面存错
      const valid = () => music.currentTrack.databaseID() === db;
      return valid() && saveArt('current track', path, valid);
    }
    const at = locate({ id, index, db });
    const valid = () => playlist(id).tracks[at].databaseID() === db;
    return saveArt(`track ${at + 1} of (first playlist whose persistent ID is ${quote(id)})`, path, valid);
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
      reply = { error: String(e.message || e), code: e.errorNumber || 1 };
    }
    output.writeData($(JSON.stringify(reply) + '\n').dataUsingEncoding($.NSUTF8StringEncoding));
  }
}
