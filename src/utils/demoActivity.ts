import type { FileActivityEvent, FileActivityKind } from './homeActivity';

interface DayBucket {
  limit: number;
  min: number;
  max: number;
}

const ACTIVITY_DAYS = 180;
const RANDOM_SEED = 20261227;
const SECONDS_PER_MINUTE = 60;
const MS_PER_SECOND = 1000;
const SECONDS_PER_HOUR = SECONDS_PER_MINUTE * SECONDS_PER_MINUTE;
const UINT32_RANGE = 2 ** 32;
const RANDOM_INCREMENT = 0x6d2b79f5;
const MIX_SHIFT_A = 15;
const MIX_MUL = 1;
const MIX_SHIFT_B = 7;
const MIX_MUL_B = 61;
const MIX_SHIFT_C = 14;
const WEEKEND_FACTOR = 0.6;
const CREATED_SHARE = 0.16;
const DELETED_SHARE = 0.05;
const LIGHT_DAY_LIMIT = 0.16;
const MEDIUM_DAY_LIMIT = 0.5;
const LIGHT_DAY_RANGE = { min: 1, max: 3 };
const MEDIUM_DAY_RANGE = { min: 4, max: 10 };
const HEAVY_DAY_RANGE = { min: 11, max: 30 };
const DAY_BUCKETS: DayBucket[] = [
  { limit: LIGHT_DAY_LIMIT, ...LIGHT_DAY_RANGE },
  { limit: MEDIUM_DAY_LIMIT, ...MEDIUM_DAY_RANGE },
  { limit: 1, ...HEAVY_DAY_RANGE },
];
// 8 点后升温，午休和晚间各有一峰，贴合日常记笔记的作息
const HOUR_WEIGHTS = [
  1, 0.6, 0.3, 0.2, 0.2, 0.3, 0.6, 1.4, 3, 6, 9, 10, 7, 7, 9, 11, 12, 12, 11, 10, 9, 8, 6, 4,
];

// 后端按场景写死的确定性随机，避免同一演示每次生成的统计图形状漂移
function createRandom(seed: number): () => number {
  let state = seed >>> 0;
  return () => {
    state = (state + RANDOM_INCREMENT) >>> 0;
    let value = Math.imul(state ^ (state >>> MIX_SHIFT_A), MIX_MUL | state);
    value = (value + Math.imul(value ^ (value >>> MIX_SHIFT_B), MIX_MUL_B | value)) ^ value;
    return ((value ^ (value >>> MIX_SHIFT_C)) >>> 0) / UINT32_RANGE;
  };
}

function pickKind(random: () => number): FileActivityKind {
  const roll = random();
  if (roll < CREATED_SHARE) return 'created';
  if (roll >= 1 - DELETED_SHARE) return 'deleted';
  return 'modified';
}

function countEventsOfDay(random: () => number, isWeekend: boolean): number {
  const roll = random();
  const bucket =
    DAY_BUCKETS.find((item) => roll < item.limit) ?? DAY_BUCKETS[DAY_BUCKETS.length - 1];
  const count = bucket.min + Math.floor(random() * (bucket.max - bucket.min + 1));
  if (!isWeekend) return count;
  return Math.max(1, Math.round(count * WEEKEND_FACTOR));
}

function pickHour(random: () => number, maxHour: number): number {
  let total = 0;
  for (let hour = 0; hour <= maxHour; hour += 1) total += HOUR_WEIGHTS[hour];
  let cursor = random() * total;
  for (let hour = 0; hour <= maxHour; hour += 1) {
    cursor -= HOUR_WEIGHTS[hour];
    if (cursor <= 0) return hour;
  }
  return maxHour;
}

function eventTimestamp(
  day: Date,
  hour: number,
  random: () => number,
  now: Date,
  isToday: boolean,
): number {
  const hourStart = new Date(day.getFullYear(), day.getMonth(), day.getDate(), hour).getTime();
  if (!isToday || hour !== now.getHours()) {
    return hourStart + Math.floor(random() * SECONDS_PER_HOUR * MS_PER_SECOND);
  }
  return hourStart + Math.floor(random() * Math.max(1, now.getTime() - hourStart));
}

export function buildDemoActivity(now: Date): FileActivityEvent[] {
  const random = createRandom(RANDOM_SEED);
  const events: FileActivityEvent[] = [];
  for (let offset = ACTIVITY_DAYS - 1; offset >= 0; offset -= 1) {
    const day = new Date(now.getFullYear(), now.getMonth(), now.getDate() - offset);
    const isWeekend = day.getDay() === 0 || day.getDay() === 6;
    const count = countEventsOfDay(random, isWeekend);
    const isToday = offset === 0;
    const maxHour = isToday ? now.getHours() : HOUR_WEIGHTS.length - 1;
    for (let index = 0; index < count; index += 1) {
      const hour = pickHour(random, maxHour);
      events.push({
        kind: pickKind(random),
        timestamp: eventTimestamp(day, hour, random, now, isToday),
      });
    }
  }
  return events.sort((left, right) => left.timestamp - right.timestamp);
}
