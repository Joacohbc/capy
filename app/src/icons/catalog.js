// Tabler outline icons, imported verbatim so the app scans nothing at runtime.
// Each drawing drops Tabler's 24x24 background path; the stroke style comes from the caller.
import svgSquare from "@tabler/icons/outline/square.svg?raw";
import svgCopy from "@tabler/icons/outline/copy.svg?raw";
import svgDeviceDesktop from "@tabler/icons/outline/device-desktop.svg?raw";
import svgFiles from "@tabler/icons/outline/files.svg?raw";
import svgSearch from "@tabler/icons/outline/search.svg?raw";
import svgRobotFace from "@tabler/icons/outline/robot-face.svg?raw";
import svgPlus from "@tabler/icons/outline/plus.svg?raw";
import svgFold from "@tabler/icons/outline/fold.svg?raw";
import svgEye from "@tabler/icons/outline/eye.svg?raw";
import svgEyeOff from "@tabler/icons/outline/eye-off.svg?raw";
import svgGitBranch from "@tabler/icons/outline/git-branch.svg?raw";
import svgArrowBarToDown from "@tabler/icons/outline/arrow-bar-to-down.svg?raw";
import svgArrowBarToUp from "@tabler/icons/outline/arrow-bar-to-up.svg?raw";
import svgRefresh from "@tabler/icons/outline/refresh.svg?raw";
import svgExternalLink from "@tabler/icons/outline/external-link.svg?raw";
import svgX from "@tabler/icons/outline/x.svg?raw";
import svgQrcode from "@tabler/icons/outline/qrcode.svg?raw";
import svgPencil from "@tabler/icons/outline/pencil.svg?raw";
import svgEraser from "@tabler/icons/outline/eraser.svg?raw";
import svgHistory from "@tabler/icons/outline/history.svg?raw";
import svgTrash from "@tabler/icons/outline/trash.svg?raw";
import svgArrowBackUp from "@tabler/icons/outline/arrow-back-up.svg?raw";
import svgArrowForwardUp from "@tabler/icons/outline/arrow-forward-up.svg?raw";
import svgBlocks from "@tabler/icons/outline/blocks.svg?raw";
import svgMarquee2 from "@tabler/icons/outline/marquee-2.svg?raw";
import svgPictureInPicture from "@tabler/icons/outline/picture-in-picture.svg?raw";
import svgPictureInPictureOff from "@tabler/icons/outline/picture-in-picture-off.svg?raw";
import svgDots from "@tabler/icons/outline/dots.svg?raw";
import svgMessages from "@tabler/icons/outline/messages.svg?raw";
import svgActivity from "@tabler/icons/outline/activity.svg?raw";
import svgPaperclip from "@tabler/icons/outline/paperclip.svg?raw";
import svgShare2 from "@tabler/icons/outline/share-2.svg?raw";
import svgDeviceFloppy from "@tabler/icons/outline/device-floppy.svg?raw";
import svgMinus from "@tabler/icons/outline/minus.svg?raw";
import svgRestore from "@tabler/icons/outline/restore.svg?raw";
import svgChevronDown from "@tabler/icons/outline/chevron-down.svg?raw";
import svgLayoutSidebar from "@tabler/icons/outline/layout-sidebar.svg?raw";
import svgSettings from "@tabler/icons/outline/settings.svg?raw";
import svgLayoutRows from "@tabler/icons/outline/layout-rows.svg?raw";
import svgArrowsMaximize from "@tabler/icons/outline/arrows-maximize.svg?raw";
import svgArrowsMinimize from "@tabler/icons/outline/arrows-minimize.svg?raw";
import svgTextWrap from "@tabler/icons/outline/text-wrap.svg?raw";
import svgTerminal from "@tabler/icons/outline/terminal.svg?raw";
import svgServer from "@tabler/icons/outline/server.svg?raw";
import svgUser from "@tabler/icons/outline/user.svg?raw";
import svgHome from "@tabler/icons/outline/home.svg?raw";
import svgChevronLeft from "@tabler/icons/outline/chevron-left.svg?raw";
import svgChevronRight from "@tabler/icons/outline/chevron-right.svg?raw";
import svgArrowUp from "@tabler/icons/outline/arrow-up.svg?raw";
import svgArrowDown from "@tabler/icons/outline/arrow-down.svg?raw";
import svgLayoutColumns from "@tabler/icons/outline/layout-columns.svg?raw";
import svgAlignLeft from "@tabler/icons/outline/align-left.svg?raw";
import svgCode from "@tabler/icons/outline/code.svg?raw";
import svgWorld from "@tabler/icons/outline/world.svg?raw";
import svgFolder from "@tabler/icons/outline/folder.svg?raw";
import svgSparkles from "@tabler/icons/outline/sparkles.svg?raw";
import svgArchive from "@tabler/icons/outline/archive.svg?raw";
import svgPackageExport from "@tabler/icons/outline/package-export.svg?raw";
import svgArrowsExchange from "@tabler/icons/outline/arrows-exchange.svg?raw";
import svgGitCompare from "@tabler/icons/outline/git-compare.svg?raw";
import svgCpu from "@tabler/icons/outline/cpu.svg?raw";
import svgGauge from "@tabler/icons/outline/gauge.svg?raw";
import svgClock from "@tabler/icons/outline/clock.svg?raw";
import svgCalendar from "@tabler/icons/outline/calendar.svg?raw";
import svgBell from "@tabler/icons/outline/bell.svg?raw";
import svgHelpCircle from "@tabler/icons/outline/help-circle.svg?raw";
import svgPresentation from "@tabler/icons/outline/presentation.svg?raw";
import svgBook from "@tabler/icons/outline/book.svg?raw";
import svgPinned from "@tabler/icons/outline/pinned.svg?raw";
import svgPinnedOff from "@tabler/icons/outline/pinned-off.svg?raw";
import svgArrowsMove from "@tabler/icons/outline/arrows-move.svg?raw";
import svgPlayerPlay from "@tabler/icons/outline/player-play.svg?raw";
import svgSend from "@tabler/icons/outline/send.svg?raw";
import svgRotateClockwise from "@tabler/icons/outline/rotate-clockwise.svg?raw";
import svgChevronUp from "@tabler/icons/outline/chevron-up.svg?raw";
import svgCheck from "@tabler/icons/outline/check.svg?raw";
import svgCircleDot from "@tabler/icons/outline/circle-dot.svg?raw";
import svgCircleMinus from "@tabler/icons/outline/circle-minus.svg?raw";
import svgCircle from "@tabler/icons/outline/circle.svg?raw";
import svgCrown from "@tabler/icons/outline/crown.svg?raw";

const BACKGROUND = "M0 0h24v24H0z";

/** Extracts the drawing paths of a Tabler outline SVG, dropping the frame background. */
export function pathsFromSvg(svg) {
  return [...svg.matchAll(/<path\b[^>]*>/g)]
    .map((match) => match[0].match(/\bd="([^"]*)"/)?.[1] ?? "")
    .filter((d) => d.trim() !== "" && d.trim() !== BACKGROUND)
    .join("");
}

const entry = (tabler, svg) => ({ tabler, d: pathsFromSvg(svg) });

export const ICONS = {
  winMinimize: entry("minus", svgMinus),
  winMaximize: entry("square", svgSquare),
  winRestore: entry("copy", svgCopy),
  monitor: entry("device-desktop", svgDeviceDesktop),
  files: entry("files", svgFiles),
  search: entry("search", svgSearch),
  agents: entry("robot-face", svgRobotFace),
  plus: entry("plus", svgPlus),
  collapse: entry("fold", svgFold),
  eye: entry("eye", svgEye),
  eyeOff: entry("eye-off", svgEyeOff),
  branch: entry("git-branch", svgGitBranch),
  pull: entry("arrow-bar-to-down", svgArrowBarToDown),
  push: entry("arrow-bar-to-up", svgArrowBarToUp),
  refresh: entry("refresh", svgRefresh),
  external: entry("external-link", svgExternalLink),
  close: entry("x", svgX),
  qr: entry("qrcode", svgQrcode),
  pencil: entry("pencil", svgPencil),
  eraser: entry("eraser", svgEraser),
  versions: entry("history", svgHistory),
  trash: entry("trash", svgTrash),
  undo: entry("arrow-back-up", svgArrowBackUp),
  redo: entry("arrow-forward-up", svgArrowForwardUp),
  blocks: entry("blocks", svgBlocks),
  select: entry("marquee-2", svgMarquee2),
  float: entry("picture-in-picture", svgPictureInPicture),
  dock: entry("picture-in-picture-off", svgPictureInPictureOff),
  more: entry("dots", svgDots),
  chat: entry("messages", svgMessages),
  activity: entry("activity", svgActivity),
  paperclip: entry("paperclip", svgPaperclip),
  share: entry("share-2", svgShare2),
  save: entry("device-floppy", svgDeviceFloppy),
  stage: entry("plus", svgPlus),
  unstage: entry("minus", svgMinus),
  discard: entry("restore", svgRestore),
  chevronDown: entry("chevron-down", svgChevronDown),
  panel: entry("layout-sidebar", svgLayoutSidebar),
  settings: entry("settings", svgSettings),
  splitDown: entry("layout-rows", svgLayoutRows),
  maximize: entry("arrows-maximize", svgArrowsMaximize),
  minimize: entry("arrows-minimize", svgArrowsMinimize),
  wrap: entry("text-wrap", svgTextWrap),
  terminal: entry("terminal", svgTerminal),
  server: entry("server", svgServer),
  user: entry("user", svgUser),
  home: entry("home", svgHome),
  chevronLeft: entry("chevron-left", svgChevronLeft),
  chevronRight: entry("chevron-right", svgChevronRight),
  up: entry("arrow-up", svgArrowUp),
  down: entry("arrow-down", svgArrowDown),
  split: entry("layout-columns", svgLayoutColumns),
  lines: entry("align-left", svgAlignLeft),
  code: entry("code", svgCode),
  globe: entry("world", svgWorld),
  folder: entry("folder", svgFolder),
  sparkles: entry("sparkles", svgSparkles),
  archive: entry("archive", svgArchive),
  archiveRestore: entry("package-export", svgPackageExport),
  swap: entry("arrows-exchange", svgArrowsExchange),
  compare: entry("git-compare", svgGitCompare),
  cpu: entry("cpu", svgCpu),
  gauge: entry("gauge", svgGauge),
  clock: entry("clock", svgClock),
  calendar: entry("calendar", svgCalendar),
  bell: entry("bell", svgBell),
  question: entry("help-circle", svgHelpCircle),
  board: entry("presentation", svgPresentation),
  skills: entry("book", svgBook),
  pin: entry("pinned", svgPinned),
  pinOff: entry("pinned-off", svgPinnedOff),
  move: entry("arrows-move", svgArrowsMove),
  play: entry("player-play", svgPlayerPlay),
  send: entry("send", svgSend),
  reset: entry("rotate-clockwise", svgRotateClockwise),
  zoomOut: entry("minus", svgMinus),
  zoomIn: entry("plus", svgPlus),
  chevronUp: entry("chevron-up", svgChevronUp),
  check: entry("check", svgCheck),
  pending: entry("circle-dot", svgCircleDot),
  skipped: entry("circle-minus", svgCircleMinus),
  neutral: entry("circle", svgCircle),
  crown: entry("crown", svgCrown),
};

export const KIT_GLYPHS = {
  cpu: "cpu",
  gauge: "gauge",
  clock: "clock",
  calendar: "calendar",
  share: "share",
  globe: "globe",
  panel: "split",
  chevronDown: "chevronDown",
  chevronRight: "chevronRight",
  play: "play",
  refresh: "refresh",
};

export const SAME_DRAWING = [
  { names: ["plus", "stage", "zoomIn"], why: "All add: a new item, a change to the stage, more zoom. Two magnifying glasses look the same at 14 px." },
  { names: ["unstage", "winMinimize", "zoomOut"], why: "The opposite of plus, and the line that every desktop uses to minimize a window." },
];

const SVG_NS = "http://www.w3.org/2000/svg";

/** Builds a 24-unit stroke icon from the catalog; unknown names warn in development. */
export function svgIcon(name, size = 16, title = undefined) {
  const icon = ICONS[name];
  if (!icon && import.meta.env?.DEV) console.warn(`[icons] unknown icon: ${name}`);
  const svg = document.createElementNS(SVG_NS, "svg");
  const attrs = {
    class: "icon",
    viewBox: "0 0 24 24",
    width: String(size),
    height: String(size),
    fill: "none",
    stroke: "currentColor",
    "stroke-width": "1.8",
    "stroke-linecap": "round",
    "stroke-linejoin": "round",
  };
  if (title) attrs.role = "img";
  else attrs["aria-hidden"] = "true";
  for (const [key, value] of Object.entries(attrs)) svg.setAttribute(key, value);
  if (title) {
    const label = document.createElementNS(SVG_NS, "title");
    label.textContent = title;
    svg.append(label);
  }
  const path = document.createElementNS(SVG_NS, "path");
  path.setAttribute("d", icon?.d ?? "");
  svg.append(path);
  return svg;
}
