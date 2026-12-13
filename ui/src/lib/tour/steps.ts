/** One step of a tour: what it points at and what it says. */
export interface TourStep {
  /** CSS selector of the control described; the step is centred when it
   * is not on screen. */
  target: string;
  title: string;
  text: string;
}

/** The review tour, shown once the folder has photos. */
export const REVIEW_TOUR: TourStep[] = [
  {
    target: "[data-testid=timeline]",
    title: "Your photos",
    text: "Every photo, oldest day first, so new arrivals join at the end. Photos taken in a burst are framed together as a series. Your photo files are never changed.",
  },
  {
    target: "button.tile",
    title: "Look closer",
    text: "Double-click a photo or press Enter to open it large. Z zooms to 100%, I shows its details, ← → go through the photos.",
  },
  {
    target: "[data-testid=open-compare]",
    title: "Compare a series",
    text: "Press C to see the selected photos, or a photo's series, side by side. B marks the best photo of the series.",
  },
  {
    target: "[data-testid=action-bar]",
    title: "Print or reject",
    text: "Choose the copies with − and +, then press Print. Reject moves the photo to the Reject folder, Undo takes the last one back. The letter on each button is its key.",
  },
  {
    target: "[data-testid=toggle-filters]",
    title: "Filter",
    text: "Show only sharp photos, the best of each series, one camera or one day.",
  },
  {
    target: "[data-testid=open-help]",
    title: "Need a hand?",
    text: "Press ? any time for every keyboard shortcut and the guides. You can replay this tour from Settings.",
  },
];
