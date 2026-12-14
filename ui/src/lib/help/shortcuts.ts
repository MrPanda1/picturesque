/** One keyboard shortcut: keys pressed together, and what they do. */
export interface Shortcut {
  keys: string[];
  action: string;
}

export interface ShortcutGroup {
  title: string;
  /** Where the keys work, when not everywhere. */
  note?: string;
  items: Shortcut[];
}

/**
 * Every keyboard shortcut, as handled by LibraryView, Loupe and Compare.
 * Keep in step with those handlers.
 */
export const SHORTCUTS: ShortcutGroup[] = [
  {
    title: "Moving around",
    items: [
      { keys: ["←", "→", "↑", "↓"], action: "Move through the photos" },
      { keys: ["Shift", "arrow"], action: "Extend the selection" },
      {
        keys: ["Space"],
        action:
          "Add the photo to the selection, or remove it; arrows then keep it",
      },
      { keys: ["Home"], action: "First photo (End: last)" },
      { keys: ["Enter"], action: "Open the photo in the loupe" },
      { keys: ["Esc"], action: "Clear the selection" },
    ],
  },
  {
    title: "Review",
    items: [
      {
        keys: ["P"],
        action:
          "Print the photo (in the timeline: each selected photo): copies to Print, the photo to Completed. Asks how many copies first, unless turned off in Settings",
      },
      { keys: ["+"], action: "One more copy (also =)" },
      { keys: ["-"], action: "One copy fewer" },
      { keys: ["1–9"], action: "Set the number of copies" },
      {
        keys: ["X"],
        action:
          "Reject the photo (in the timeline: each selected photo) to the Reject folder",
      },
      {
        keys: ["U"],
        action:
          "Undo the latest print, reprint or reject; again steps back. Also on the Printed tab",
      },
    ],
  },
  {
    title: "Series",
    items: [
      { keys: ["C"], action: "Compare the selection, or the photo's series" },
      { keys: ["B"], action: "Make this the best photo of its series" },
      { keys: ["S"], action: "Split the series before this photo" },
      { keys: ["J"], action: "Join this photo to the one before it" },
    ],
  },
  {
    title: "Photo (loupe)",
    items: [
      { keys: ["←", "→"], action: "Previous or next photo" },
      { keys: ["Z"], action: "Zoom to 100%" },
      { keys: ["I"], action: "Show or hide the photo's details" },
      { keys: ["R"], action: "Switch between the RAW and the JPEG" },
      { keys: ["Esc"], action: "Back to the timeline" },
    ],
  },
  {
    title: "Compare",
    items: [
      { keys: ["←", "→"], action: "Previous or next photo" },
      { keys: ["L"], action: "Show 2 or 4 photos" },
      { keys: ["Z"], action: "Zoom all photos together" },
      { keys: ["Shift", "arrow"], action: "Pan while zoomed" },
      { keys: ["B"], action: "Choose the best photo of the series" },
      { keys: ["P"], action: "Print the active photo" },
      { keys: ["X"], action: "Reject the active photo" },
      { keys: ["Esc"], action: "Back to the timeline" },
    ],
  },
  {
    title: "How many copies?",
    note: "In the question before printing",
    items: [
      { keys: ["↑", "↓"], action: "One copy more or fewer" },
      { keys: ["0–9"], action: "Type the number of copies" },
      { keys: ["R"], action: "Toggle rejecting the rest of the series" },
      { keys: ["Enter"], action: "Print" },
      { keys: ["Esc"], action: "Cancel; nothing is printed" },
    ],
  },
  {
    title: "Anywhere",
    items: [
      { keys: ["F"], action: "Full screen, or back to the window" },
      { keys: ["Esc"], action: "Leave full screen (before anything else)" },
      { keys: ["?"], action: "Show these shortcuts and help" },
    ],
  },
];

const DOCS = "https://denyszorinets.github.io/picturesque/docs";

/** Guides opened in the browser from Help. */
export const GUIDES: { label: string; url: string }[] = [
  {
    label: "Your first review",
    url: `${DOCS}/getting-started/first-cull.html`,
  },
  { label: "Documentation", url: `${DOCS}/` },
  {
    label: "Report a problem",
    url: "https://github.com/denyszorinets/picturesque/issues",
  },
];
