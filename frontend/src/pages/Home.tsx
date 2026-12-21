import { useEffect, useRef, useState } from 'react';
import {
  ArrowRight,
  ArrowUpRight,
  Check,
  ChevronDown,
  Copy,
  Headphones,
  ListMusic,
  Menu,
  Monitor,
  Moon,
  Pause,
  Play,
  Repeat1,
  Search,
  Shuffle,
  SkipBack,
  SkipForward,
  Sun,
  Terminal,
  Volume2,
  X,
  Radio,
  CalendarDays,
  ChartNoAxesCombined,
  Music2,
} from 'lucide-react';
import { categories, commands, normalize } from '../services/commands';
import { useUI } from '../stores/ui';
import './Home.scss';

const sections = [
  ['features', 'Tính năng'],
  ['commands', 'Lệnh Discord'],
  ['start', 'Hướng dẫn'],
  ['preview', 'Quản trị'],
];
const songs = [
  { name: 'Midnight Drive', artist: 'Luna Park', art: 'drive', length: 232 },
  { name: 'Ocean Lights', artist: 'Blue Hour', art: 'ocean', length: 192 },
  { name: 'Late Night', artist: 'The Satellites', art: 'dusk', length: 245 },
];
const cover = (i: number) => `/assets/${songs[i].art}.webp`;
const time = (s: number) => `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`;
const logo = (
  <a className="wordmark" href="/">
    <img alt="" width="36" height="36" src="/assets/favicon.svg" />
    Discord Control
  </a>
);

function Player() {
  const [index, setIndex] = useState(0),
    [playing, setPlaying] = useState(true),
    [progress, setProgress] = useState(84);
  const [repeat, setRepeat] = useState(false),
    [reverse, setReverse] = useState(false),
    [visible, setVisible] = useState(true);
  const player = useRef<HTMLDivElement>(null);
  const song = songs[index],
    next = (n: number) => (index + (reverse ? -n : n) + songs.length) % songs.length;
  function select(i: number) {
    setIndex(i);
    setProgress(0);
  }
  useEffect(() => {
    const observer = new IntersectionObserver(([e]) => setVisible(e.isIntersecting));
    observer.observe(player.current!);
    return () => observer.disconnect();
  }, []);
  useEffect(() => {
    if (!playing || !visible) return;
    const id = setInterval(() => {
      if (!document.hidden) setProgress((v) => v + 1);
    }, 1000);
    return () => clearInterval(id);
  }, [playing, visible]);
  useEffect(() => {
    if (progress >= song.length) select(repeat ? index : next(1));
  }, [progress, song.length]);
  return (
    <div
      ref={player}
      className={`demo ${song.art} ${playing && visible ? 'running' : ''}`}
      role="region"
      aria-label="Trình phát minh họa, không có âm thanh"
    >
      <div className="room">
        <Volume2 size={18} /> Phòng nghe nhạc <small>Demo</small>
        <span className="listeners" aria-hidden>
          {['T', 'M', 'A'].map((a) => (
            <b key={a}>{a}</b>
          ))}
        </span>
      </div>
      <div className="record">
        <img key={index} alt="" src={cover(index)} width="124" height="124" />
        <div>
          <small>
            <i className="meters">
              <i />
              <i />
              <i />
              <i />
            </i>
            {playing ? 'Đang phát' : 'Tạm dừng'}
          </small>
          <h2>{song.name}</h2>
          <span>{song.artist}</span>
        </div>
      </div>
      <div className="signal">
        {Array.from({ length: 78 }, (_, n) => (
          <i
            key={n}
            className={n < (progress / song.length) * 78 ? 'played' : ''}
            style={{ height: `${15 + Math.abs(Math.cos(n * 8) * Math.sin(n * 0.19)) * 84}%` }}
          />
        ))}
        <input
          type="range"
          aria-label="Tua bản minh họa"
          value={progress}
          max={song.length}
          onChange={(e) => setProgress(+e.target.value)}
        />
      </div>
      <div className="times">
        <span>{time(progress)}</span>
        {time(song.length)}
      </div>
      <div className="transport">
        <button
          aria-label="Đảo hàng chờ"
          aria-pressed={reverse}
          onClick={() => setReverse(!reverse)}
        >
          <Shuffle size={19} />
        </button>
        <button aria-label="Bài trước" onClick={() => select(next(-1))}>
          <SkipBack fill="currentColor" />
        </button>
        <button aria-label={playing ? 'Tạm dừng' : 'Phát'} onClick={() => setPlaying(!playing)}>
          {playing ? <Pause fill="currentColor" /> : <Play fill="currentColor" />}
        </button>
        <button aria-label="Bài tiếp" onClick={() => select(next(1))}>
          <SkipForward fill="currentColor" />
        </button>
        <button aria-label="Lặp bài" aria-pressed={repeat} onClick={() => setRepeat(!repeat)}>
          <Repeat1 size={20} />
        </button>
      </div>
      <div className="upnext">
        <ListMusic size={17} />
        Tiếp theo
      </div>
      {[next(1), next(2)].map((i) => (
        <button className="song" key={i} onClick={() => select(i)}>
          <img src={cover(i)} width="36" height="36" alt="" />
          <strong>{songs[i].name}</strong>
          <span>{songs[i].artist}</span>
          <time>{time(songs[i].length)}</time>
        </button>
      ))}
    </div>
  );
}

function Explorer() {
  const [q, setQ] = useState(''),
    [filter, setFilter] = useState(0),
    [more, setMore] = useState(false),
    [copied, setCopied] = useState('');
  const search = useRef<HTMLInputElement>(null);
  const notify = useUI((s) => s.notify);
  useEffect(() => {
    function key(e: KeyboardEvent) {
      if (
        e.key === '/' &&
        !e.ctrlKey &&
        !e.metaKey &&
        !document.querySelector('dialog[open]') &&
        document.activeElement !== search.current
      ) {
        e.preventDefault();
        search.current?.focus();
      }
    }
    document.addEventListener('keydown', key);
    return () => document.removeEventListener('keydown', key);
  }, []);
  useEffect(() => {
    const timer = setTimeout(() => setCopied(''), 1800);
    return () => clearTimeout(timer);
  }, [copied]);
  const rows = commands.filter(
    ([name, group, text]) =>
      (!filter || group === filter) && normalize(`/${name} ${text}`).includes(normalize(q)),
  );
  const limit = !q && !filter && !more;
  return (
    <section id="commands">
      <small>Tra cứu nhanh</small>
      <h2>Lệnh Discord</h2>
      <label className="find">
        <Search size={20} />
        <input
          type="search"
          ref={search}
          placeholder="Tìm lệnh hoặc chức năng…"
          aria-label="Tìm lệnh"
          value={q}
          onChange={(e) => setQ(e.target.value)}
        />
        <kbd>/</kbd>
      </label>
      <div className="choices">
        {categories.map((c, i) => (
          <button key={c} aria-pressed={filter === i} onClick={() => setFilter(i)}>
            {c}
            {!i && ` (${commands.length})`}
          </button>
        ))}
      </div>
      <div className="catalog">
        {(limit ? rows.slice(0, 6) : rows).map(([name, , text, args, example]) => (
          <article key={name}>
            <details>
              <summary>
                <code>/{name}</code> {args}
                <ChevronDown size={16} />
                <p>{text}</p>
              </summary>
              <p>
                Ví dụ:{' '}
                <code>
                  /{name} {example}
                </code>
              </p>
            </details>
            <button
              aria-label={`Sao chép /${name}`}
              onClick={async () => {
                try {
                  await navigator.clipboard.writeText(`/${name} `);
                  setCopied(name);
                  notify(`Đã sao chép /${name}`);
                } catch {
                  notify('Không thể sao chép. Hãy chọn lệnh thủ công.', true);
                }
              }}
            >
              {copied === name ? <Check /> : <Copy size={18} />}
            </button>
          </article>
        ))}
      </div>
      {!rows.length && <p>Không tìm thấy lệnh. Thử từ khóa khác hoặc chọn Tất cả.</p>}
      {!q && !filter && (
        <button className="outline expand" onClick={() => setMore(!more)}>
          {more ? 'Thu gọn' : `Xem cả ${commands.length} lệnh`}
        </button>
      )}
    </section>
  );
}

const features = [
  [
    Music2,
    'Cùng chọn nhạc',
    'Dán liên kết playlist hoặc tìm theo tên bài hát. Ai trong phòng cũng có thể góp bài vào hàng chờ.',
  ],
  [
    Radio,
    'Kết nối voice',
    'Gọi bot vào kênh bạn đang trò chuyện. Dùng /resume để tiếp tục sau khi mất kết nối.',
  ],
  [
    CalendarDays,
    'Hẹn giờ thông báo',
    'Đặt giờ nhắc cả nhóm trước buổi nghe nhạc, một lần hoặc lặp lại mỗi tuần.',
  ],
  [
    ChartNoAxesCombined,
    'Theo dõi hoạt động',
    'Xem lại lịch sử phát, những bài được yêu thích và các lệnh dùng nhiều nhất.',
  ],
] as const;
const previews = [
  ['Tổng quan', 'Discord Gateway', 'Lavalink', 'Kết nối', 'Kết nối'],
  ['Trình phát', 'Midnight Drive', 'Ocean Lights', 'Đang phát', 'Tiếp theo'],
  ['Máy chủ', 'Phòng chung', 'Góc học tập', 'Đang bật', 'Đã tắt'],
  ['Thống kê', 'Bài đã phát', 'Lệnh đã dùng', '128', '246'],
];
const examples = [
  ['Phát nhạc', '/play query:Midnight Drive', 'Đang phát Midnight Drive', '03:52'],
  ['Thêm playlist', '/queue', 'Ocean Lights · Late Night', '2 bài chờ'],
  ['Khôi phục', '/resume', 'Tiếp tục từ vị trí đã lưu', '01:24'],
];
function TryCommands() {
  const [i, choose] = useState(0);
  return (
    <div className="try">
      <div>
        <small>Thử lệnh · Minh họa</small>
        <div className="choices">
          {examples.map(([label], index) => (
            <button key={label} aria-pressed={i === index} onClick={() => choose(index)}>
              {label}
            </button>
          ))}
        </div>
      </div>
      <div aria-live="polite">
        <code>{examples[i][1]}</code>
        <div key={i} className="reply">
          <img src="/assets/favicon.svg" width="25" height="25" alt="Discord Control" />
          {examples[i][2]}
          <b>{examples[i][3]}</b>
        </div>
      </div>
    </div>
  );
}
export function Home() {
  const theme = useUI((s) => s.theme),
    setTheme = useUI((s) => s.setTheme);
  const [active, setActive] = useState(''),
    [scrolled, setScrolled] = useState(false),
    [preview, setPreview] = useState(0);
  const menu = useRef<HTMLDialogElement>(null);
  const notifications = useUI((s) => s.toasts);
  const reduce = matchMedia('(prefers-reduced-motion: reduce)').matches;
  useEffect(() => {
    const observer = new IntersectionObserver((entries) => {
      for (const entry of entries)
        if (entry.isIntersecting) {
          entry.target.classList.add('revealed');
          observer.unobserve(entry.target);
        }
    });
    document.querySelectorAll('.bento article').forEach((el) => observer.observe(el));
    const scroll = () => {
      setScrolled(scrollY > 20);
      setActive(
        sections
          .filter(
            ([id]) => document.getElementById(id)!.getBoundingClientRect().top < innerHeight * 0.55,
          )
          .at(-1)?.[0] || '',
      );
    };
    scroll();
    window.addEventListener('scroll', scroll, { passive: true });
    return () => {
      observer.disconnect();
      window.removeEventListener('scroll', scroll);
    };
  }, []);
  const nav = sections.map(([id, text]) => (
    <a
      key={id}
      aria-current={active === id ? 'location' : undefined}
      href={`#${id}`}
      onClick={() => menu.current?.close()}
    >
      {text}
    </a>
  ));
  const themeButton = (
    <button
      aria-label={`Giao diện: ${theme === 'dark' ? 'Tối' : theme === 'white' ? 'Sáng' : 'Hệ thống'}`}
      title="Đổi giao diện"
      onClick={() => setTheme(theme === 'dark' ? 'white' : theme === 'white' ? 'auto' : 'dark')}
    >
      {theme === 'dark' ? (
        <Moon size={19} />
      ) : theme === 'white' ? (
        <Sun size={19} />
      ) : (
        <Monitor size={19} />
      )}
    </button>
  );
  const sample = previews[preview];
  return (
    <div className="pulse-home">
      <div className="public-feedback" role="status">
        {notifications.at(-1)?.message}
      </div>
      <a href="#top" className="m3-skip">
        Bỏ qua điều hướng
      </a>
      <header className={scrolled ? 'solid' : ''}>
        <div>
          {logo}
          <nav>{nav}</nav>
          {themeButton}
          <a className="outline" href="/login">
            Đăng nhập <ArrowUpRight size={17} />
          </a>
          <button
            className="mobile-menu"
            aria-label="Mở menu điều hướng"
            onClick={() => menu.current?.showModal()}
          >
            <Menu />
          </button>
        </div>
      </header>
      <dialog ref={menu} aria-label="Điều hướng">
        <button aria-label="Đóng menu" onClick={() => menu.current?.close()}>
          <X />
        </button>
        {nav}
        <a href="/login">Đăng nhập</a>
      </dialog>
      <main>
        <div
          id="top"
          onPointerMove={(e) => {
            if (!reduce && e.pointerType === 'mouse' && innerWidth > 850) {
              e.currentTarget.style.setProperty(
                '--drift',
                `${(e.clientX / innerWidth - 0.5) * 14}px`,
              );
            }
          }}
        >
          <div className="hero">
            <div className="intro">
              <div className="eyebrow">
                <Headphones size={16} /> Bot âm nhạc cho Discord
              </div>
              <h1>
                Bật nhạc lên.
                <br />
                <em>Kéo gần nhau.</em>
              </h1>
              <p>
                Chia sẻ playlist, cùng chọn bài và nghe nhạc với bạn bè ngay trong kênh thoại
                Discord.
              </p>
              <div className="actions">
                <a className="cta" href="#start">
                  Bắt đầu ngay <ArrowRight size={19} />
                </a>
                <a className="outline" href="#commands">
                  <Terminal size={19} />
                  Khám phá lệnh
                </a>
              </div>
            </div>
            <div className="stage">
              <Player />
            </div>
          </div>
        </div>
        <section id="features">
          <small>Tính năng</small>
          <h2>Cho những buổi nghe chung</h2>
          <TryCommands />
          <div className="bento">
            {features.map(([Icon, title, desc], i) => (
              <article key={title}>
                <Icon />
                <h3>{title}</h3>
                <p>{desc}</p>
                <div aria-hidden>
                  {i === 0 ? (
                    <>
                      {songs.map((s, j) => (
                        <img
                          key={s.art}
                          src={cover(j)}
                          width="84"
                          height="84"
                          alt=""
                          loading="lazy"
                        />
                      ))}
                    </>
                  ) : i === 1 ? (
                    <>
                      <Volume2 /> Phòng chung{' '}
                      <i className="meters">
                        <i />
                        <i />
                        <i />
                        <i />
                      </i>
                    </>
                  ) : i === 2 ? (
                    <>
                      <CalendarDays />
                      Thứ Sáu <b>20:00</b>
                    </>
                  ) : (
                    Array.from({ length: 18 }, (_, n) => (
                      <i key={n} style={{ height: 12 + ((n * 17) % 50) }} />
                    ))
                  )}
                </div>
              </article>
            ))}
          </div>
        </section>
        <Explorer />
        <section id="start">
          <small>Hướng dẫn</small>
          <h2>Nghe bài đầu tiên</h2>
          <div className="steps">
            {[
              ['Vào kênh thoại', 'Chọn một kênh trong máy chủ đã có bot.', '/join'],
              [
                'Chọn một bài',
                'Gõ /play, rồi nhập tên bài hát hoặc dán liên kết.',
                '/play query:Lạc Trôi',
              ],
              ['Cùng nghe nhạc', 'Xem hàng chờ hoặc chuyển bài bằng /skip.', '/queue'],
            ].map(([title, desc, cmd], i) => (
              <article key={title}>
                <small>0{i + 1}</small>
                <h3>{title}</h3>
                <p>{desc}</p>
                <code>{cmd}</code>
              </article>
            ))}
          </div>
        </section>
        <section id="preview">
          <div>
            <small>Dành cho quản trị viên</small>
            <h2>Điều khiển từ trình duyệt</h2>
            <p>Quản lý nhiều máy chủ, sắp xếp hàng chờ và theo dõi hoạt động ở cùng một nơi.</p>
            <a className="cta" href="/login">
              Mở trang quản trị <ArrowUpRight size={18} />
            </a>
          </div>
          <div className="sample">
            <small>Bản xem trước · Dữ liệu minh họa</small>
            <div className="choices">
              {previews.map(([label], i) => (
                <button key={label} aria-pressed={preview === i} onClick={() => setPreview(i)}>
                  {label}
                </button>
              ))}
            </div>
            <div key={preview}>
              {[1, 2].map((i) => (
                <p key={i}>
                  {sample[i]}
                  <b>{sample[i + 2]}</b>
                </p>
              ))}
            </div>
          </div>
        </section>
      </main>
      <footer>
        {logo}
        <nav>{nav}</nav>
        {themeButton}
      </footer>
    </div>
  );
}
