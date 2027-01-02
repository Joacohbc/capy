import { expect, it } from "vitest";
import { expiryOf, isExpired } from "@/boards/expiry.js";

const NOW = new Date(2026, 0, 15, 10).getTime();
const HOUR = 3_600_000;

it("reads a length of time, a day until it ends and a moment", () => {
  expect(expiryOf("12h", NOW)).toBe(NOW + 12 * HOUR);
  expect(expiryOf(" 7d ", NOW)).toBe(NOW + 7 * 24 * HOUR);
  expect(expiryOf("2026-01-15", NOW)).toBe(new Date(2026, 0, 16).getTime());
  expect(expiryOf("2026-02-01T12:00:00Z", NOW)).toBe(Date.UTC(2026, 1, 1, 12));
  expect(expiryOf("2026-02-01T12:00:00.123456Z", NOW)).toBe(Date.UTC(2026, 1, 1, 12, 0, 0, 123));
  expect(expiryOf("2026-02-01T12:00", NOW)).toBe(new Date(2026, 1, 1, 12).getTime());
});

it("ends a day at midnight where the clock changes at that hour", () => {
  const zone = process.env.TZ;
  process.env.TZ = "America/Havana";
  const end = expiryOf("2027-03-14", NOW);
  expect([new Date(end).getDate(), new Date(end).getHours()]).toEqual([15, 0]);
  if (zone === undefined) delete process.env.TZ;
  else process.env.TZ = zone;
});

it("refuses the past and what is not a date", () => {
  for (const text of ["", "0h", "-1d", "7", "7 days", "1.5h", "99999d", "2026-01-14", "2026-02-30", "2026-02-30T12:00:00Z", "2026-13-01", "2026-02-01T25:00", "2020-01-01T00:00Z", "tomorrow", "Jan 20 2026"]) expect(expiryOf(text, NOW), text).toBeNull();
});

it("expires at its moment, and never without one", () => {
  expect([isExpired({ expires: NOW }, NOW), isExpired({ expires: NOW + 1 }, NOW), isExpired({}, NOW)]).toEqual([true, false, false]);
});
