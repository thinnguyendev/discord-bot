import { useState } from 'react';
import { Link } from 'react-router-dom';
import { AudioLines, Pause, Play, SkipForward, X } from 'lucide-react';
import { changed, errorMessage, save, type Player } from '../services/api';
import { useUI } from '../stores/ui';

export function MiniPlayer({ sessions, preferred }: { sessions: Player[]; preferred: string }) {
  const [busy, setBusy] = useState(false),
    [hidden, dismiss] = useState('');
  const notify = useUI((s) => s.notify);
  const candidates = sessions
    .filter((p) => p.connected && p.currentTrack && !p.halted)
    .sort((a, b) => a.guildId.localeCompare(b.guildId));
  const player = candidates.find((p) => p.guildId === preferred) ?? candidates[0];
  if (!player?.currentTrack || hidden === player.guildId) return null;
  const { guildId, guildName, paused, currentTrack } = player;
  async function control(action: string) {
    setBusy(true);
    try {
      await save(`/music/${guildId}/control`, { action }, 'POST');
      changed();
    } catch (e) {
      notify(errorMessage(e), true);
    } finally {
      setBusy(false);
    }
  }
  return (
    <aside className="mini" aria-label="Trình phát thu nhỏ">
      <AudioLines size={20} />
      <Link to={`/music?guild=${guildId}`}>
        <strong>{currentTrack.info.title}</strong>
        <span>
          {guildName || guildId} · {paused ? 'Tạm dừng' : 'Đang phát'}
        </span>
      </Link>
      <button
        className="icon-btn"
        disabled={busy}
        aria-label={paused ? 'Tiếp tục' : 'Tạm dừng'}
        onClick={() => control(paused ? 'resume' : 'pause')}
      >
        {paused ? <Play size={18} /> : <Pause size={18} />}
      </button>
      <button
        className="icon-btn"
        disabled={busy}
        aria-label="Bỏ qua"
        onClick={() => control('skip')}
      >
        <SkipForward size={18} />
      </button>
      <button className="icon-btn" aria-label="Ẩn trình phát" onClick={() => dismiss(guildId)}>
        <X size={18} />
      </button>
    </aside>
  );
}
