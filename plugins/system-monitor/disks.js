// Pure parsing of `df` output into the filesystems worth a meter: real, local, one per device.

const SKIPPED_TYPES = new Set(["tmpfs", "devtmpfs", "squashfs", "overlay", "efivarfs", "ramfs", "proc", "sysfs", "nsfs", "autofs", "fuse.snapfuse", "fuse.portal", "fuse.gvfsd-fuse"]);
// `/etc` holds the files Docker bind-mounts into a container (hosts, resolv.conf): not disks.
const SKIPPED_TARGETS = /^\/(boot|snap|var\/snap|run|dev|sys|proc|etc)(\/|$)/;
export const MAX_DISKS = 4;

/** Asks df for exact bytes of local filesystems only (`-l` never blocks on a dead network mount). */
export const DF_ARGV = ["df", "-B1", "-l", "--output=source,fstype,size,used,avail,target", ...[...SKIPPED_TYPES].flatMap((t) => ["-x", t])];

/**
 * `df --output=source,fstype,size,used,avail,target` → `[{ source, fstype, size, used, avail, target, share }]`.
 * The mount point is the last column and may contain spaces. `share` is used / (used + avail), like df's Use%:
 * blocks reserved for root do not count as free.
 */
export function parseDf(text) {
  const rows = [];
  for (const line of String(text ?? "").split("\n").slice(1)) {
    const cols = line.trim().split(/\s+/);
    if (cols.length < 6) continue;
    const [source, fstype, size, used, avail] = cols;
    const nums = [size, used, avail].map(Number);
    if (nums.some((n) => !Number.isFinite(n))) continue;
    const target = line.trim().replace(/^(\S+\s+){5}/, "");
    rows.push({ source, fstype, size: nums[0], used: nums[1], avail: nums[2], target, share: nums[1] + nums[2] > 0 ? nums[1] / (nums[1] + nums[2]) : 0 });
  }
  return rows;
}

const rank = (d) => (d.target === "/" ? 0 : d.target === "/home" ? 1 : 2);

/** One entry per device (the shortest mount point: bind mounts and btrfs subvolumes repeat it), "/" first, then fullest. */
export function pickDisks(rows, max = MAX_DISKS) {
  const byDevice = new Map();
  for (const d of rows) {
    if (d.size <= 0 || SKIPPED_TYPES.has(d.fstype) || SKIPPED_TARGETS.test(d.target)) continue;
    const prev = byDevice.get(d.source);
    if (!prev || d.target.length < prev.target.length) byDevice.set(d.source, d);
  }
  return [...byDevice.values()].sort((a, b) => rank(a) - rank(b) || b.share - a.share).slice(0, max);
}

/** The disk to summarize in one line: the fullest one. */
export const fullest = (disks) => disks.reduce((best, d) => (!best || d.share > best.share ? d : best), null);

/** Short label for a mount point: "/" stays, "/home" → "home", "/mnt/My Data" → "My Data". */
export const diskLabel = (target) => (target === "/" ? "/" : target.split("/").filter(Boolean).pop() ?? target);
