import catalog from './catalog.json';

export const categories = [
  'Tất cả',
  'Âm nhạc',
  'Hàng chờ',
  'Voice',
  'Tiện ích',
  'Quản trị',
  'Cộng đồng',
  'Trò chơi',
];
export const commands = catalog as [string, number, string, string?, string?][];
export const normalize = (s: string) =>
  s.toLowerCase().normalize('NFD').replace(/\p{M}/gu, '').replaceAll('đ', 'd').trim();
