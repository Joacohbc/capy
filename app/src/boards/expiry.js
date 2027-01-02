// When a board is out of date, which its agent says. Nothing is deleted then: it only goes apart.

const UNITS = { h: 3_600_000, d: 86_400_000 };
const DATE = /^(\d{4})-(\d{2})-(\d{2})$/;
const DATE_TIME = /^(\d{4})-(\d{2})-(\d{2})T\d{2}:\d{2}(:\d{2}(\.\d+)?)?(Z|[+-]\d{2}:\d{2})?$/;

/** A day lasts until it ends here. */
function endOfDay([, year, month, day]) {
  const midnight = (days) => new Date(Number(year), Number(month) - 1, Number(day) + days);
  const isReal = midnight(0).getMonth() === Number(month) - 1 && midnight(0).getDate() === Number(day);
  return isReal ? midnight(1).getTime() : NaN;
}

function timeOf(text, now) {
  const length = /^(\d{1,4})([hd])$/.exec(text);
  if (length) return now + Number(length[1]) * UNITS[length[2]];
  const date = DATE.exec(text);
  if (date) return endOfDay(date);
  const moment = DATE_TIME.exec(text);
  return moment && endOfDay(moment) ? Date.parse(text) : NaN;
}

/** `12h`, `7d` or an ISO date → milliseconds, or null when it is another thing or is not in the future. */
export function expiryOf(text, now) {
  const time = timeOf(text.trim(), now);
  return time > now ? time : null;
}

export const isExpired = (board, now) => board.expires != null && board.expires <= now;
