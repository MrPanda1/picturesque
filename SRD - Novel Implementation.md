**Photo Review & Print Queue Manager**

**Software Requirements Specification (SRS)**

**Version:** 1.0  
**Status:** Approved for initial development  
**Target Platform:** Windows 10 / Windows 11  
**Application Type:** Standalone desktop application

**1\. Project Overview**

**1.1 Purpose**

Develop a lightweight desktop application that monitors a designated folder for incoming camera photographs, provides an interface for quickly reviewing and selecting photographs, and routes approved or rejected photographs into designated folders.

Approved photographs are copied into a separate print queue folder monitored by an external printer application. The printer automatically prints one copy of each image placed in this folder and subsequently moves printed files into its own archive folder.

The application must support requesting multiple copies of a photograph by creating multiple uniquely named files in the print queue.

The primary goal is to provide a fast, intuitive photo-review workflow suitable for high-volume event photography and printing.

**1.2 Primary Objectives**

1. Automatically detect newly imported photographs.
2. Provide a fast, visually focused photo-review interface.
3. Allow users to compare multiple photographs of the same subject.
4. Support printing a configurable number of copies.
5. Automatically route rejected and processed photographs into designated folders.
6. Prevent filename collisions and incomplete file transfers.
7. Recover gracefully from application interruptions.
8. Operate entirely locally without requiring a server, internet connection, or cloud service.

**1.3 Intended Use**

The application is intended for a photography station where:

- A camera automatically transfers photographs into a designated folder.
- An operator reviews photographs on a computer.
- The operator selects photographs for printing or rejection.
- An external printing application monitors a separate folder and automatically prints incoming files.

The application must remain independent of the specific camera and printer models, provided they support the described folder-based workflows.

**2\. Technology Requirements**

**2.1 Technology Stack**

The application will use the following technologies:

| **Component**                  | **Technology**           |
| ------------------------------ | ------------------------ |
| Desktop framework              | Tauri 2                  |
| Backend                        | Rust                     |
| Frontend                       | HTML, CSS, JavaScript    |
| Filesystem monitoring          | Rust notify crate        |
| Image processing               | Rust image crate         |
| EXIF metadata                  | Rust kamadak-exif crate  |
| Application settings           | Local JSON configuration |
| Session and processing history | SQLite                   |
| Native folder selection        | Tauri dialog plugin      |

**2.2 Platform Requirements**

- Windows 10 and Windows 11 are the initial target platforms.
- The application must run without requiring developer tools or a separately installed runtime.
- The application should be distributed as a standalone Windows installer.
- The architecture should avoid unnecessary Windows-specific dependencies where practical, preserving the possibility of future macOS support.

**2.3 Operational Requirements**

- No internet connection required.
- No server required.
- No user accounts or authentication required.
- No cloud storage required.
- All application settings and processing history must remain local.

**3\. Folder Configuration**

**3.1 Required Folders**

The application must allow users to independently configure four directories.

| **Folder** | **Purpose**          | **Application Behavior**                  |
| ---------- | -------------------- | ----------------------------------------- |
| Review     | Incoming photographs | Monitored for new images                  |
| Print      | Approved photographs | Receives copies for printing              |
| Reject     | Rejected photographs | Receives rejected originals               |
| Completed  | Processed originals  | Receives originals submitted for printing |

The printer's own archive directory is external to this application and must not be managed by it.

**3.2 Folder Selection**

- Users must be able to select directories using native Windows folder selection dialogs.
- Folder paths must persist between application launches.
- The application must validate that configured folders exist or can be created.
- Users must be able to change folder locations through Settings.
- The Print folder may reside on a different drive from the other folders.

**3.3 Folder Validation**

The application must prevent unsafe folder configurations.

Examples:

- The Print folder must not be inside the Review folder.
- The Reject and Completed folders must not overlap with the Review folder.
- The application must not allow the same directory to serve incompatible purposes.
- Unavailable or inaccessible directories must generate a clear error message.

**4\. Photo Import and Monitoring**

**4.1 Supported Formats**

Version 1 supports:

- JPEG (.jpg)
- JPEG (.jpeg)

Other formats, including RAW, CR2, CR3, PNG, and TIFF, are outside the initial scope.

**4.2 Automatic Monitoring**

The application must continuously monitor the configured Review folder while running.

When a new photograph is detected:

1. Detect the filesystem event.
2. Wait until the file has finished transferring.
3. Confirm that its size has stabilized.
4. Verify that it is a readable JPEG.
5. Extract available EXIF metadata.
6. Generate a preview/thumbnail.
7. Add it to the review queue.

Filesystem monitoring must handle duplicate notifications and temporary filesystem events without creating duplicate queue entries.

**4.3 Incomplete Transfers**

The application must not attempt to display or process photographs while they are still being written by the camera import software.

File stability should be determined through repeated size checks and successful image decoding.

Files that cannot be read must be reported without being automatically deleted or moved.

**4.4 Sorting**

Photographs should be presented chronologically, using EXIF capture timestamps when available.

If EXIF timestamps are unavailable, filesystem timestamps should be used as a fallback.

**5\. Photo Review Interface**

**5.1 Main Interface**

The primary interface must prioritize displaying the selected photograph.

Required elements:

- Large photograph preview.
- Previous and Next navigation.
- Thumbnail strip.
- Current filename.
- Current queue position.
- Number of unreviewed photographs.
- Copy-count selector.
- Print button.
- Reject button.
- Group View / All Photos toggle.

The interface should be suitable for maximized or full-screen operation.

**5.2 Image Display**

- Preserve the original photograph's aspect ratio.
- Automatically correct image orientation using EXIF metadata.
- Provide fit-to-screen viewing.
- Support zooming, preferably using the mouse wheel.
- Avoid unnecessary image recompression or quality reduction.

The original JPEG data must be preserved when preparing print files.

**5.3 Navigation**

Users must be able to navigate between photographs using:

- On-screen Previous / Next controls.
- Keyboard arrow keys.
- Thumbnail selection.
- Mouse-wheel navigation.

New photographs must automatically appear in the queue without requiring an application restart.

New arrivals must not unexpectedly interrupt or replace the photograph currently being reviewed.

**5.4 Keyboard Shortcuts**

| **Key**     | **Action**                 |
| ----------- | -------------------------- |
| Left Arrow  | Previous photograph        |
| Right Arrow | Next photograph            |
| Up Arrow    | Previous group             |
| Down Arrow  | Next group                 |
| Enter       | Print selected photograph  |
| Delete      | Reject selected photograph |
| +           | Increase copy count        |
| \-          | Decrease copy count        |
| 1–9         | Set copy count             |
| F           | Toggle full-screen         |
| Escape      | Exit full-screen           |

Keyboard shortcuts must not accidentally trigger multiple operations from a single key press.

**6\. Photo Grouping and Comparison**

**6.1 Grouping Modes**

The application must support two viewing modes.

**Group View**

- Automatically groups photographs taken close together.
- Displays one representative thumbnail per group.
- Allows the user to open a group and browse its photographs.

**All Photos**

- Displays every photograph individually.
- Maintains chronological ordering.
- Allows normal individual-photo navigation.

**6.2 Grouping Logic**

The initial grouping threshold will be 10 seconds.

Photographs whose capture timestamps fall within the configured grouping interval should be grouped together.

The grouping interval must be configurable through Settings.

Grouping must use EXIF capture timestamps when available.

**6.3 Group Independence**

Grouping is strictly a presentation feature.

- Each photograph must remain independently selectable.
- Printing one photograph must not print the remaining photographs in its group.
- Rejecting one photograph must not reject the entire group.
- Users must be able to compare all photographs within a group before making a selection.

**7\. Print Processing**

**7.1 Copy Selection**

The main review screen must include an inline copy-count selector.

Requirements:

- Default copy count: 1.
- Minimum: 1.
- Maximum: 99.
- Users must be able to increment or decrement the count.
- Keyboard shortcuts should be supported.
- Printing should not require an additional confirmation dialog.

**7.2 Print Workflow**

When the user selects Print:

1. Validate the requested copy count.
2. Generate a unique filename for each requested copy.
3. Prepare the requested number of image files in a staging directory outside the monitored Print folder.
4. Preserve the original JPEG image data.
5. Verify that all staged files are complete and readable.
6. Move the staged files into the configured Print folder.
7. Move the original photograph into Completed.
8. Record the operation in the application database.
9. Automatically advance to the next unreviewed photograph.

**7.3 Multiple Copies**

The printer processes one copy per file.

Therefore, requesting N copies must generate exactly N distinct files.

Example:

Original:

IMG_1234.JPG

Requested copies: 3

Generated files:

- IMG_1234_001_a81f.jpg
- IMG_1234_002_a82f.jpg
- IMG_1234_003_a83f.jpg

**7.4 Filename Collision Prevention**

Generated filenames must be unique, even when:

- The camera reuses filenames.
- Multiple photographs have the same original filename.
- Previous print jobs have used the same filename.
- Multiple copies of one photograph are requested.

A unique identifier should be incorporated into generated filenames.

The application must never silently overwrite an existing file.

**7.5 Print Queue Isolation**

The application must not:

- Delete files from the Print folder.
- Modify files after they have been submitted.
- Move files into the printer's archive directory.
- Interfere with the printer's own monitoring or processing.

The external printer software remains responsible for printing and archiving.

**7.6 Original File Handling**

After successfully submitting the requested copies, the original photograph must be moved from Review into Completed.

The original must not be deleted.

**8\. Rejection Processing**

When the user selects Reject:

1. Move the original photograph from Review into Reject.
2. Record the rejection in the application database.
3. Automatically advance to the next unreviewed photograph.

The application should support a configurable rejection confirmation setting.

Rejected photographs must not be submitted to the printer.

**9\. Undo and Recovery**

**9.1 Undo**

The application must provide an Undo Last Action feature.

Supported operations:

**Undo Reject**

- Move the original photograph from Reject back into Review.
- Restore it to the review queue.

**Undo Print**

- Only available if the generated print files remain in the Print folder.
- Remove the queued print copies.
- Restore the original from Completed to Review.

Undo Print must not be available if the printer has already consumed any of the generated files.

The application must clearly communicate when an action cannot be undone.

**9.2 Persistent State**

The application must retain processing history across launches.

SQLite should track:

- Imported photographs.
- File paths and identifying metadata.
- Processing status.
- Requested copy counts.
- Generated filenames.
- Processing timestamps.
- Incomplete operations.
- Undo eligibility.

**9.3 Crash Recovery**

The application must recover gracefully from unexpected shutdowns.

On startup:

1. Load the previous session.
2. Identify incomplete operations.
3. Compare recorded operations against actual filesystem contents.
4. Identify photographs that may require recovery.
5. Present ambiguous operations to the user rather than automatically duplicating prints.

The system must minimize the possibility of duplicate printing or lost originals.

Exactly-once physical printing cannot be guaranteed if the printer consumes a file immediately before an application crash and the application has not yet recorded that event.

**10\. Application Settings**

The Settings screen must provide:

| **Setting**           | **Initial Default** |
| --------------------- | ------------------- |
| Review folder         | User configured     |
| Print folder          | User configured     |
| Reject folder         | User configured     |
| Completed folder      | User configured     |
| Grouping threshold    | 10 seconds          |
| Initial copy count    | 1                   |
| Maximum copy count    | 99                  |
| Automatically advance | Enabled             |
| Confirm rejection     | Enabled             |
| EXIF auto-rotation    | Enabled             |
| Remember session      | Enabled             |
| Startup behavior      | Manual              |
| Application window    | Maximized           |

All settings must persist between launches.

**11\. Error Handling**

The application must provide understandable error messages for:

- Review folder unavailable.
- Print folder unavailable.
- Reject or Completed folder unavailable.
- Insufficient disk space.
- File access denied.
- Incomplete or corrupt JPEG.
- Duplicate filename.
- Failed file copy.
- Failed file move.
- Database access failure.
- Filesystem monitoring failure.
- Incomplete processing operation.

Errors must not result in silently discarded photographs.

When an operation fails, the original should remain available wherever possible, and the application should communicate the recovery action required.

**12\. Performance Requirements**

The application should be optimized for event photography workflows.

Initial performance targets:

- Display existing photographs without requiring manual imports.
- Automatically detect new photographs shortly after they finish transferring.
- Navigate between previously loaded photographs without noticeable delay.
- Generate thumbnails without blocking the review interface.
- Support several hundred photographs in a single session.
- Avoid loading every full-resolution photograph into memory simultaneously.
- Handle multiple incoming files without interrupting the current review.

The application should use thumbnail caching and asynchronous image processing.

**13\. Security and Data Integrity**

- All filesystem operations must be restricted to configured directories and their intended staging locations.
- The application must never overwrite existing photographs.
- Original photographs must remain intact until successfully processed.
- Generated print files must preserve original image quality.
- Staging files must not appear in the printer's monitored directory until complete.
- Application configuration and processing history must remain local.
- No telemetry or external data transmission is required.

**14\. Installation and Distribution**

The application should be distributed as a standalone Windows installer.

The installation must:

- Include all required application dependencies.
- Require no separate Rust, Node.js, Python, or database installation.
- Support Windows 10 and Windows 11.
- Provide a straightforward installation and uninstall process.
- Preserve user configuration and processing history during normal application upgrades.

The application should be launchable manually through a desktop shortcut or Start Menu entry.

**15\. Development Phases**

**Phase 1 — Application Foundation**

- Create Tauri application.
- Establish Rust backend and JavaScript frontend.
- Implement Settings.
- Implement folder selection.
- Implement filesystem monitoring.
- Detect and validate incoming JPEG files.
- Display basic photo previews.

**Phase 2 — Photo Review**

- Build the main review interface.
- Implement thumbnail navigation.
- Implement full-screen preview and zoom.
- Implement EXIF orientation.
- Implement Group View and All Photos.
- Implement keyboard shortcuts.

**Phase 3 — Print Management**

- Implement inline copy selection.
- Implement unique filename generation.
- Implement staging and print submission.
- Implement Reject and Completed folder handling.
- Implement Undo.
- Implement SQLite session persistence.
- Implement crash recovery.

**Phase 4 — Testing and Packaging**

- Test with simulated camera imports.
- Test with simulated printer consumption.
- Test large batches of photographs.
- Test duplicate filenames.
- Test incomplete file transfers.
- Test filesystem permission failures.
- Test unexpected application termination.
- Generate Windows installer.
- Document installation and configuration.

**16\. Acceptance Criteria**

The initial release will be considered complete when all of the following are satisfied:

1. The application can be installed and launched on Windows 10/11 without developer tools.
2. Users can configure all four required folders.
3. New JPEG photographs automatically appear in the review queue.
4. Incomplete file transfers are not displayed as completed photographs.
5. Users can navigate between photographs using the interface and keyboard.
6. Users can switch between Group View and All Photos.
7. Groups are formed using configurable capture-time thresholds.
8. Users can independently print or reject photographs within a group.
9. Users can request between 1 and 99 copies.
10. Each requested copy produces one uniquely named JPEG in Print.
11. Generated files are not exposed to the printer before they are complete.
12. The original photograph moves into Completed after successful submission.
13. Rejected originals move into Reject.
14. Existing photographs are never silently overwritten.
15. Undo works when the relevant files remain available.
16. Application state persists across restarts.
17. Incomplete operations are identified and recoverable after a crash.
18. The application does not interfere with the external printer's archive process.
19. The application operates entirely offline.
20. The application can process several hundred photographs without becoming unusably slow.

**17\. Future Enhancements (Out of Scope for Version 1)**

Potential future improvements include:

- Canon RAW image support (CR2/CR3).
- macOS application build.
- Touchscreen-optimized interface.
- Side-by-side comparison mode.
- Automatic duplicate-image detection.
- Configurable print profiles.
- Image cropping and rotation.
- Exposure and color adjustments.
- Additional printer queue monitoring.
- Multiple print destinations.
- Configurable automatic grouping rules beyond capture time.
- Session statistics and print counts.

These features should not delay the initial release.

**18\. Final Architecture**

The intended architecture is:

**Camera / EOS Utility**  
↓  
**Review Folder**  
↓  
**Tauri Photo Review Application**

- Folder monitoring
- JPEG decoding
- EXIF metadata
- Photo grouping
- User selection
- Print/reject processing
- Persistent session state

↓ Approved photograph

**Print Folder**  
↓  
**External Printer Software**  
↓  
**Physical Printer**  
↓  
**Printer Archive Folder**

Rejected photographs go to Reject, and successfully submitted originals go to Completed.

The application is responsible for photo selection and queue preparation. The external printer software remains responsible for actual printing and print-file archiving.