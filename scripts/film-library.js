// 只读地记下 Apple Music 里的歌单，给宣传片用。不改动、不播放
const m=Application('Music'); const a=m.playlists; const [ids,names,kinds,sp]=[a.persistentID(),a.name(),a.class(),a.specialKind()];
const out=[]; ids.forEach((id,i)=>{ if(sp[i]!=='none'||kinds[i]==='folderPlaylist')return; const t=a[i].tracks; out.push({id,name:names[i],db:t.databaseID(),title:t.name(),artist:t.artist(),album:t.album(),seconds:t.duration(),liked:t.favorited()}); });
JSON.stringify(out)
