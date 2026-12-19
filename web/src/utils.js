export const DAY_LONG = ['Sunday', 'Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday'];
export const DAY_SHORT = ['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat'];
export const DAY_MIN = ['S', 'M', 'T', 'W', 'T', 'F', 'S'];

const pad = (value) => String(value).padStart(2, '0');

export function toDateStr(date) {
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}`;
}

export function todayStr() {
  return toDateStr(new Date());
}

export function parseDateStr(value) {
  if (!value) return null;
  const [year, month, day] = value.split('-').map(Number);
  if (!year || !month || !day) return null;
  const date = new Date(year, month - 1, day);
  return Number.isNaN(date.getTime()) ? null : date;
}

export function addDays(dateStr, days) {
  const date = parseDateStr(dateStr) || new Date();
  date.setDate(date.getDate() + days);
  return toDateStr(date);
}

export function startOfWeekStr(dateStr) {
  const date = parseDateStr(dateStr) || new Date();
  const offset = (date.getDay() + 6) % 7; // Monday is the first working day.
  date.setDate(date.getDate() - offset);
  return toDateStr(date);
}

export function startOfMonthStr(dateStr) {
  const date = parseDateStr(dateStr) || new Date();
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-01`;
}

export function endOfMonthStr(dateStr) {
  const date = parseDateStr(dateStr) || new Date();
  const last = new Date(date.getFullYear(), date.getMonth() + 1, 0);
  return toDateStr(last);
}

export function monthShift(dateStr, months) {
  const date = parseDateStr(dateStr) || new Date();
  const target = new Date(date.getFullYear(), date.getMonth() + months, 1);
  return { from: toDateStr(target), to: toDateStr(new Date(target.getFullYear(), target.getMonth() + 1, 0)) };
}

export function inclusiveDays(from, to) {
  const a = parseDateStr(from);
  const b = parseDateStr(to);
  if (!a || !b) return 0;
  return Math.round((b - a) / 86400000) + 1;
}

export function splitDateRange(from, to, maxDays = 31) {
  const chunks = [];
  if (!from || !to || from > to) return chunks;
  let cursor = from;
  while (cursor <= to) {
    const daysLeft = inclusiveDays(cursor, to);
    const span = Math.min(maxDays, daysLeft);
    const end = addDays(cursor, span - 1);
    chunks.push({ from: cursor, to: end });
    cursor = addDays(end, 1);
  }
  return chunks;
}

export function parseLocalDateTime(value) {
  if (!value) return null;
  const match = value.match(/^(\d{4})-(\d{2})-(\d{2})[T ](\d{2}):(\d{2})(?::(\d{2}))?/);
  if (!match) return null;
  return new Date(
    Number(match[1]),
    Number(match[2]) - 1,
    Number(match[3]),
    Number(match[4]),
    Number(match[5]),
    Number(match[6] || 0)
  );
}

export function formatDateLong(dateStr) {
  const date = parseDateStr(dateStr);
  if (!date) return '';
  return date.toLocaleDateString('en-GB', {
    weekday: 'long',
    day: 'numeric',
    month: 'long',
    year: 'numeric',
  });
}

export function formatDateShort(dateStr) {
  const date = parseDateStr(dateStr);
  if (!date) return '';
  return date.toLocaleDateString('en-GB', {
    weekday: 'short',
    day: 'numeric',
    month: 'short',
  });
}

export function formatDateMedium(dateStr) {
  const date = parseDateStr(dateStr);
  if (!date) return '';
  return date.toLocaleDateString('en-GB', { day: 'numeric', month: 'short', year: 'numeric' });
}

export function formatTime(value) {
  if (!value) return '—';
  const raw = String(value).includes('T') ? String(value).split('T')[1] : String(value);
  const [hourRaw, minuteRaw] = raw.split(':');
  const hour = Number(hourRaw);
  const minute = Number(minuteRaw);
  if (Number.isNaN(hour) || Number.isNaN(minute)) return raw;
  const suffix = hour >= 12 ? 'PM' : 'AM';
  const displayHour = hour % 12 || 12;
  return `${displayHour}:${pad(minute)} ${suffix}`;
}

export function formatDateTime(value) {
  if (!value) return 'Never';
  const [datePart, timePart] = String(value).split('T');
  if (!timePart) return formatDateMedium(datePart);
  return `${formatDateShort(datePart)} · ${formatTime(timePart)}`;
}

export function timeAgo(value) {
  const date = parseLocalDateTime(value);
  if (!date) return 'Never';
  const seconds = Math.max(0, Math.round((Date.now() - date.getTime()) / 1000));
  if (seconds < 45) return 'Just now';
  const minutes = Math.round(seconds / 60);
  if (minutes < 60) return `${minutes} min ago`;
  const hours = Math.round(minutes / 60);
  if (hours < 24) return `${hours} hr ago`;
  if (hours < 48) return 'Yesterday';
  return formatDateShort(toDateStr(date));
}

export function formatDuration(totalMinutes) {
  const minutes = Math.max(0, Math.round(Number(totalMinutes) || 0));
  if (minutes === 0) return '0m';
  const hours = Math.floor(minutes / 60);
  const rest = minutes % 60;
  if (hours === 0) return `${rest}m`;
  if (rest === 0) return `${hours}h`;
  return `${hours}h ${rest}m`;
}

export function formatHours(totalMinutes) {
  const hours = Math.max(0, Number(totalMinutes) || 0) / 60;
  return hours >= 10 ? hours.toFixed(1) : hours.toFixed(2).replace(/0$/, '');
}

export function formatPercent(value) {
  const number = Number(value) || 0;
  return `${Math.round(number)}%`;
}

export function initials(name = '') {
  const parts = String(name).trim().split(/\s+/).filter(Boolean);
  if (parts.length === 0) return '?';
  if (parts.length === 1) return parts[0].slice(0, 2).toUpperCase();
  return `${parts[0][0]}${parts[parts.length - 1][0]}`.toUpperCase();
}

const AVATAR_TONES = ['mint', 'amber', 'blue', 'rose', 'violet', 'teal', 'sand'];

export function avatarTone(seed = '') {
  let hash = 0;
  for (let i = 0; i < seed.length; i += 1) hash = (hash * 31 + seed.charCodeAt(i)) >>> 0;
  return AVATAR_TONES[hash % AVATAR_TONES.length];
}

const STATUS = {
  present: { label: 'Present', tone: 'green' },
  late: { label: 'Late', tone: 'amber' },
  early: { label: 'Early leave', tone: 'orange' },
  absent: { label: 'Absent', tone: 'red' },
  pending: { label: 'Not yet in', tone: 'slate' },
  incomplete: { label: 'Incomplete', tone: 'violet' },
  off: { label: 'Rest day', tone: 'slate' },
  inactive: { label: 'Inactive', tone: 'slate' },
};

export function statusMeta(status) {
  return STATUS[status] || { label: status || 'Unknown', tone: 'slate' };
}

export function greetingForNow() {
  const hour = new Date().getHours();
  if (hour < 12) return 'Good morning';
  if (hour < 17) return 'Good afternoon';
  return 'Good evening';
}

export function toDateTimeInput(date = new Date()) {
  return `${toDateStr(date)}T${pad(date.getHours())}:${pad(date.getMinutes())}`;
}

export function csvCell(value) {
  const text = value === null || value === undefined ? '' : String(value);
  return /[",\r\n]/.test(text) ? `"${text.replace(/"/g, '""')}"` : text;
}

export function downloadCsv(filename, headers, rows) {
  const lines = [headers, ...rows].map((row) => row.map(csvCell).join(','));
  const content = `\uFEFF${lines.join('\r\n')}`;
  const blob = new Blob([content], { type: 'text/csv;charset=utf-8;' });
  const url = URL.createObjectURL(blob);
  const link = document.createElement('a');
  link.href = url;
  link.download = filename;
  document.body.appendChild(link);
  link.click();
  link.remove();
  window.setTimeout(() => URL.revokeObjectURL(url), 1000);
}

export function clampNumber(value, min, max, fallback) {
  const number = Number(value);
  if (!Number.isFinite(number)) return fallback;
  return Math.min(max, Math.max(min, number));
}
