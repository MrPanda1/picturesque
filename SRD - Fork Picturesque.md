**Photo Review & Print Station**

**Software Requirements Specification**

**Project:** Picturesque Fork – Photo Review & Print Station  
**Target platform:** Windows 10 and Windows 11  
**Starting project:** [Picturesque](https://github.com/denyszorinets/picturesque)  
**Architecture:** Tauri 2, Rust, Svelte 5, TypeScript, SQLite  
**Document status:** Initial requirements for implementation  
**Product name:** the product ships as **LionsLens** (renamed 2026-12-13). This document keeps its original title; "the application" below means LionsLens.

**1\. Project Overview**

**1.1 Purpose**

Create a lightweight, keyboard-driven photo review application for a Windows-based photo printing workflow.

The application will be based on Picturesque, retaining its existing **Cull in Place** functionality for browsing photographs, grouping similar images, and comparing photographs. The application will be customized to support an immediate print-or-reject workflow.

The primary use case is reviewing photographs imported from a camera into a designated folder. An operator reviews each photograph and chooses to either:

- **Print:** Generate the requested number of copies in a designated print-output folder, then move the original photograph into a Completed folder.
- **Reject:** Immediately move the original photograph into a Reject folder.

The print-output folder is monitored by separate printer software. That software prints each file once and subsequently moves it into its own archive folder. Therefore, multiple copies must be represented by multiple individual files.

**1.2 Design Goals**

1. Minimize the time required to review and process photographs.
2. Maximize screen space dedicated to photograph previews.
3. Make Print and Reject immediate actions rather than deferred culling decisions.
4. Preserve Picturesque's existing browsing, series grouping, and comparison capabilities.
5. Remove unnecessary AI functionality and associated dependencies.
6. Ensure that photographs are never silently lost or overwritten.
7. Keep the application usable without an internet connection.

**1.3 Out of Scope**

- Camera connectivity or camera control.
- Photograph editing, retouching, or color correction.
- Direct printer control or printer-driver integration.
- Monitoring printer completion or managing the printer software's archive.
- RAW image processing.
- Cloud synchronization or online accounts.
- AI-based photo critique, face detection, or aesthetic scoring.

**2\. Technology and Existing Functionality**

**2.1 Foundation**

Fork Picturesque and retain its existing application architecture:

- Tauri 2 desktop shell.
- Rust backend.
- Svelte 5 and TypeScript frontend.
- SQLite database.
- Existing JPEG decoding, metadata extraction, thumbnail generation, and image display functionality.

Prefer modifying existing application functionality over introducing replacement systems.

**2.2 Functionality to Retain**

- Cull in Place folder workflow.
- Existing folder monitoring and discovery of newly added photographs, subject to verification in the fork.
- JPEG thumbnail generation and full-resolution previews.
- EXIF metadata extraction, including capture timestamps and orientation.
- Series grouping.
- Side-by-side or multi-image comparison.
- Keyboard navigation.
- Existing folder-selection and session functionality.
- Persistent application settings.

**2.3 Functionality to Remove**

Remove functionality that is unnecessary for this application:

- AI photo critique and scoring.
- CLIP image and text encoders.
- AI-based face and eye detection.
- AI-based text search.
- AI model downloads and model-management UI.
- Personal taste models.
- AI-dependent image embeddings and similarity features.
- Other AI-specific settings, screens, and dependencies.

Retain non-AI perceptual hashing where useful for series grouping and similar-photo discovery.

The goal is to reduce application complexity, dependencies, installation size, and background processing.

**3\. Folder Configuration**

The application must support four independently configurable folders.

| **Folder** | **Purpose**                                                        |
| ---------- | ------------------------------------------------------------------ |
| Review     | Original photographs imported from the camera and awaiting review. |
| Print      | Generated print files consumed by external printer software.       |
| Reject     | Original photographs rejected by the operator.                     |
| Completed  | Original photographs that have been sent to the print workflow.    |

**3.1 Folder Requirements**

- All four folders must be configurable through the application settings.
- Folder selections must persist between application launches.
- The Review folder must be compatible with Picturesque's Cull in Place workflow.
- The Print folder may reside on a different drive from the Review folder.
- The application must validate folder selections and warn about invalid or conflicting folder configurations.
- The application must not overwrite existing files in any destination.
- The application must not create recursive folder-watching behavior by accidentally watching its own output folders.

**3.2 Original Photograph Handling**

The application must operate directly on the original photographs in the Review folder.

It must not create a separate Clean library or duplicate all incoming photographs as part of the normal review workflow.

When an operator prints or rejects a photograph, the original must be moved out of the Review folder immediately.

**4\. Photo Review Interface**

**4.1 Main Interface**

The primary interface should be optimized for rapid photo review.

Prioritize:

1. Large photograph preview.
2. Thumbnail strip or series navigation.
3. Print and Reject actions.
4. Copy-count selector.
5. Basic photograph information and review progress.

Remove or hide unnecessary UI elements inherited from Picturesque, including AI scores, AI critique panels, and unrelated library-management controls.

The application should open maximized by default, with an optional full-screen viewing mode.

**4.2 Navigation**

The operator must be able to:

- Navigate to the previous photograph.
- Navigate to the next photograph.
- Browse photographs individually.
- Browse photographs grouped into series.
- Compare multiple photographs within a series.
- See the current photograph's filename.
- See the current position and total number of photographs awaiting review.

Series grouping must remain a display and navigation feature. Every photograph must receive its own independent Print or Reject decision.

*Changed 2026-12-13 after station testing: the one exception is Print, which can also reject the other photographs of the printed photograph's series (§6.1, ADR-0023).*

**4.3 New Photographs**

The application should retain Picturesque's existing mechanism for detecting photographs added to the active Review folder.

New photographs should become available for review without requiring the operator to restart the application or manually re-import the folder.

The implementation must verify how newly discovered photographs interact with the current browsing position and existing series.

**5\. Photo Grouping**

**5.1 Automatic Grouping**

Retain Picturesque's existing non-AI series grouping functionality.

Grouping should use:

- EXIF capture timestamps.
- Configurable time thresholds.
- Perceptual image hashes where available.

The initial default grouping threshold should be 10 seconds.

Where possible, retain the existing ability to manually split or join series.

**5.2 Grouping Behavior**

- Grouping must not automatically apply Print or Reject decisions to other photographs in the series, except as the operator asks when printing (§6.1).
- Processing one photograph must not remove or modify other photographs in the same series, except for that opt-in reject.
- When a photograph is moved out of the Review folder, the UI and series membership must update accordingly.
- The operator must still be able to review individual photographs independently.

**6\. Print Workflow**

**6.1 Print Action**

The primary Print action should be bound to the **P** key.

When the operator presses P:

1. Read the selected copy count.
2. Generate the requested number of individual JPEG files from the selected original.
3. Give every generated file a unique filename.
4. Place the generated files into the configured Print folder.
5. Move the original photograph into the Completed folder.
6. Update the application's review history and current session.
7. Advance to the next photograph when auto-advance is enabled.

Print offers an optional copies confirmation, on by default: a small dialog names the photo, starts at the selected copy count, lets the operator change it (arrows, typed digits, − and + buttons) and prints with Enter, or cancels with Esc. The count chosen applies to that print only. It can be turned off in Settings, and then P prints at once with no confirmation.

*Changed 2026-12-12 after station testing: operators who are not comfortable with computers wanted to see and confirm the number of copies before printing (ADR-0021). Print, Reject, Undo and the copy count are also on large labelled buttons at the bottom of the review screen, the keys staying as shortcuts.*

When one photograph that belongs to a series is printed, Print can also reject the series' other photographs: the print dialog shows "Reject the other photos of the series" (R toggles it), ticked by default from the setting "Reject rest of series on Print" (on by default); with the copies dialog off the setting applies directly. Printing several selected photographs never rejects anything. After the print is committed, each other member of the series (as catalogued at that moment) is rejected one by one as an ordinary journaled Reject; a Reject that fails stops the rest and the print stands, with a message saying why. A photograph that is already gone is skipped, and photographs arriving later are untouched.

*Changed 2026-12-13 after station testing: the operator printed the best frame of a burst from the loupe and wanted the rest of the burst cleared (ADR-0023). The loupe also shows a "Best" badge next to the file name when the shown photograph is its series' best.*

**6.2 Copy Selection**

- Copy count must be visible in the primary review interface.
- The default copy count must be 1.
- The operator must be able to change the count without opening a separate dialog (the optional copies confirmation in §6.1 is a second chance to change it, not the only one).
- Supported range: 1–99 copies.
- The selected copy count should persist while reviewing photographs, until changed by the operator.
- Keyboard shortcuts should support quickly increasing and decreasing the count.

**6.3 Output Filenames**

Each generated copy must be a separate JPEG file.

Generated filenames must:

- Be unique, even when multiple photographs have the same original filename.
- Avoid overwriting files already in the Print folder.
- Retain a recognizable relationship to the original filename.
- Be compatible with the external printer software.
- Use a consistent naming convention.

For example, printing three copies of IMG_1234.jpg could produce:

- IMG_1234_001.jpg
- IMG_1234_002.jpg
- IMG_1234_003.jpg

If any proposed filename already exists, the application must generate an alternative unique name.

**6.4 Print File Integrity**

The application must not expose incomplete files to the external printer software.

Generated files should be staged outside the watched Print folder, verified, and then moved into the Print folder only after generation is complete.

Where possible, the final move into the Print folder should be atomic.

The application must handle Print and Completed folders on different drives safely. Cross-volume moves may require copying, verifying, and then deleting the original.

**6.5 Original File Handling**

After all requested print files have been successfully staged and committed to the Print folder, the original must be moved into Completed.

If print-file generation or delivery fails, the original must remain in Review and the operator must receive a clear error message.

The application must never move the original into Completed when it has failed to create the requested number of print files.

**6.6 Reprint**

A **Printed** tab, next to Review, lists the photos printed today, newest first and grouped by day, with a Show more button for earlier days. Each print and each reprint is its own row, with the photo, its name, the time, the number of copies and a Reprint mark for reprints.

A large **Reprint** button on each row sends more copies of that photo to the Print folder from the Completed folder:

- The original stays in Completed; nothing else moves.
- The copy count is chosen as for Print (§6.1, §6.2), including the optional copies confirmation.
- Copies are staged, verified and committed as in §6.4, with names that continue the photo's numbering (§6.3).
- A reprint is journaled, recovered and undone like a print (§9). It is refused, with nothing sent, when the photo is no longer in Completed or was changed there.

*Added 2026-12-12 after station testing: operators need to print a photo again (another copy for a customer, a jammed printer) after it left Review (ADR-0022).*

**6.7 Paper count**

The printer does 150 prints per pack of paper and ink. The application shows how many prints are left in the current pack: an "N prints left" button in the action bar and on the Printed tab. It turns amber at 10 or fewer and red, "Out of paper", at 0 or fewer.

- The count is derived from the journal, not stored as a counter: the prints left that the operator set, minus the copies that reached Print since, plus the copies an Undo removed from Print. A copy the printer already took is not given back by Undo. It may go below zero.
- Pressing the button opens a "Paper and ink" editor: type the prints left, or press "New paper (150)".
- The print dialog warns when fewer prints are left than requested, but never blocks a print.
- The pack size (default 150, 1–9999) is a setting, "Prints per pack of paper and ink".
- The Statistics tab starts with "Prints by day" (last 30 days: photos and copies per day). The Printed tab's day headings show the same two numbers.
- Operator-facing text says "paper" or "paper and ink", never "ribbon".

*Added 2026-12-14 after station testing (ADR-0024).*

**7\. Reject Workflow**

**7.1 Reject Action**

The Reject action should be bound to the **X** key.

When the operator presses X:

1. Move the original photograph from Review into Reject.
2. Update the application's review history and current session.
3. Advance to the next photograph when auto-advance is enabled.

Reject should be an immediate action, replacing Picturesque's existing deferred reject-flag workflow.

**7.2 Reject File Handling**

- Preserve the original JPEG without modification.
- Never overwrite an existing file in Reject.
- Resolve filename collisions using a unique filename.
- Handle cross-volume moves safely.
- Display an error if the move cannot be completed.
- Do not silently mark a photograph rejected if the file remains in Review.

A confirmation prompt should be configurable, but disabled by default to support rapid review.

**8\. Keyboard Shortcuts**

The following shortcuts should be supported:

| **Key**     | **Action**                 |
| ----------- | -------------------------- |
| Left Arrow  | Previous photograph        |
| Right Arrow | Next photograph            |
| P           | Print selected photograph  |
| X           | Reject selected photograph |
| \+ / =      | Increase copy count        |
| \-          | Decrease copy count        |
| 1–9         | Set copy count             |
| U           | Undo most recent action    |
| F           | Toggle full-screen mode    |
| Esc         | Exit full-screen mode      |

Shortcuts should be configurable where practical.

The existing Picturesque keyboard shortcuts should be reviewed to avoid conflicts with retained comparison and navigation functionality.

**9\. Undo and Recovery**

**9.1 Undo**

The application should support undoing the most recent Print or Reject action.

**Reject undo:**

- Move the rejected original back into Review.
- Restore its review state and position where possible.

**Print undo:**

- Restore the original from Completed to Review.
- Remove the generated print files only if they are still present in the Print folder.
- Never attempt to delete files that have already been consumed or moved by the external printer software.
- If any print files have already been consumed, explain that the operation cannot be fully undone.

**Reprint undo:** remove the reprint's files still in the Print folder, under the same rules as Print undo; the original stays in Completed. *Added 2026-12-12 after station testing (§6.6, ADR-0022).*

**Undo of a Print that rejected the rest of its series:** one Undo reverts the whole batch: the Rejects newest first, then the Print, each as its own undo operation. If one fails partway, Undo stops and a further Undo continues with the rest. Undo never reaches an operation outside the batch. *Changed 2026-12-13 after station testing (§6.1, ADR-0023).*

**9.2 Error Handling**

The application must handle:

- Missing or inaccessible folders.
- Files locked by another process.
- Incomplete camera imports.
- Invalid or corrupted JPEGs.
- Disk-full conditions.
- Permission errors.
- Filename collisions.
- Failed file moves or copies.
- Application shutdown during file processing.

The application should wait until a newly detected JPEG is stable and readable before presenting it as ready for review.

**9.3 Transaction Safety**

Print and Reject actions must be implemented as recoverable operations.

The application should record the operation and its progress in SQLite so it can detect incomplete actions after an unexpected shutdown.

The application must avoid silently repeating print-file generation after a restart.

Physical printing is controlled by external software, so exactly-once physical printing cannot be guaranteed if that software consumes a file immediately before an application failure. The application should preserve enough history to identify and explain such cases.

**10\. Metadata and Sidecars**

The application should continue reading EXIF metadata for timestamps and image orientation.

For this focused workflow:

- SQLite should be the authoritative record of Print and Reject decisions.
- XMP sidecar generation should be disabled unless a retained Picturesque feature explicitly requires it.
- Moving a photograph must not leave behind orphaned sidecars.
- If sidecars are required by retained functionality, they must be moved alongside their associated photograph.

The application should not modify the original JPEG's image data or metadata during normal review and routing.

**11\. Settings**

The settings interface should support:

| **Setting**                 | **Initial Default** |
| --------------------------- | ------------------- |
| Review folder               | User-selected       |
| Print folder                | User-selected       |
| Reject folder               | User-selected       |
| Completed folder            | User-selected       |
| Default copy count          | 1                   |
| Maximum copy count          | 99                  |
| Series grouping threshold   | 10 seconds          |
| Auto-advance after action   | Enabled             |
| Confirm before rejecting    | Disabled            |
| Confirm copies before print | Enabled             |
| Reject rest of series on Print | On               |
| Prints per pack of paper    | 150                 |
| EXIF orientation correction | Enabled             |
| Remember previous session   | Enabled             |
| Start maximized             | Enabled             |

All settings must persist between application launches.

The application should launch manually and should not require a background Windows service.

**12\. Performance and Reliability**

- The application should remain responsive when reviewing several hundred photographs.
- Full-resolution photographs should be loaded on demand.
- Thumbnail generation should not block normal navigation.
- Background folder monitoring and metadata extraction should not interrupt the review experience.
- The application should avoid unnecessary AI or other expensive background processing.
- File operations should provide clear progress or feedback when they take noticeable time.
- The application should not lose track of photographs that arrive while the operator is reviewing other photographs.

**13\. Acceptance Criteria**

The fork is considered ready for operational use when all of the following are satisfied:

1. The application builds and runs on Windows 10 and Windows 11.
2. The application can open an existing folder using Cull in Place.
3. Newly added JPEG photographs become available for review without restarting the application.
4. The operator can browse photographs individually and in automatically grouped series.
5. The operator can compare photographs within a series.
6. Pressing P with a copy count of 1 creates exactly one JPEG in Print and moves the original to Completed.
7. Pressing P with a copy count of 3 creates exactly three separate JPEG files in Print and moves the original to Completed.
8. Pressing X immediately moves the original into Reject.
9. No action overwrites an existing file.
10. The application does not expose partially generated files to printer software.
11. Failed print operations leave the original in Review.
12. Undo works when the relevant files are still available.
13. The application recovers gracefully from unexpected shutdowns.
14. AI models and AI-specific dependencies are no longer required.
15. The application remains usable offline.

**14\. Implementation Phases**

**Phase 1 – Fork and Simplification**

- Fork Picturesque.
- Establish a working Windows development build.
- Identify the Cull in Place workflow and existing folder-monitoring implementation.
- Remove AI-specific UI, dependencies, model management, and background processing.
- Retain JPEG browsing, EXIF, thumbnails, and non-AI series grouping.

**Phase 2 – Review Interface**

- Simplify the primary review screen.
- Maximize photograph preview space.
- Retain thumbnail navigation and comparison.
- Add the inline copy selector.
- Implement the revised keyboard shortcuts.

**Phase 3 – Immediate File Routing**

- Implement Print action.
- Generate multiple unique JPEG files.
- Stage and safely publish print files.
- Move originals into Completed.
- Implement immediate Reject behavior.
- Update SQLite records and active folder state.

**Phase 4 – Recovery and Reliability**

- Implement Undo.
- Add operation tracking and recovery.
- Handle cross-volume operations.
- Test filename collisions, locked files, and interrupted operations.

**Phase 5 – Packaging and Deployment**

- Build a Windows installer.
- Test on a clean Windows installation.
- Verify operation with the actual external printer software.
- Document initial configuration and routine use.

**15\. Key Architectural Principle**

**Preserve Picturesque's photo-review capabilities; replace its photo-management workflow.**

The fork should not become a general-purpose photo library manager. It should be a focused photo-review station that uses Picturesque's existing strengths while making Print and Reject immediate, predictable file operations.

The existing Cull in Place workflow should remain the foundation wherever possible. New code should be limited primarily to the simplified interface, immediate file routing, print-copy generation, and transaction recovery.