Error handling
==============

Which test covers each failure of SRD §9.2, per action. Tests live under
``crates/app/src/``; ``r/`` is ``routing/tests/`` and ``p/`` is
``pipeline/tests/``. Failures are injected with ``MemFs`` in
``crates/app/src/testing.rs`` (``set_locked``, ``set_space``,
``set_space_unknown``, ``set_read_only``, ``set_unreadable``,
``set_undeletable``, ``delete_dir``, ``volume``, ``set_writing``, ``crash``).

Every failure leaves each file complete in one place and says so:
*Could not X: reason. It is still in Review.* (or *in the Reject / Completed
folder*). When the file or the whole Review folder is gone it says
*Nothing was moved.*; a print with copies already in Print waits for
**Send the remaining** or **Cancel print**.

.. list-table::
   :header-rows: 1
   :widths: 14 14 14 14 14 14 14

   * - Failure
     - Print
     - Reject
     - Undo reject / print
     - Finish / Cancel
     - Arrival scan
     - Startup recovery
   * - Locked file
     - ``r/print_resolve::a_failed_move_to_completed_waits_and_finish_retries_it``,
       ``r/errors::a_copy_that_cannot_enter_print_says_so_and_waits``
     - ``r/failures::a_failure_partway_puts_back_the_files_already_moved``
     - ``r/failures::undo_fails_clearly_when_the_photo_cannot_go_back``,
       ``r/errors::undo_print_failures_leave_it_in_completed``,
       ``r/print_undo::undo_print_restores_the_original_and_removes_copies_still_in_print``
     - ``r/errors::cancel_that_cannot_remove_a_staged_copy_says_what_to_do``
     - ``p/incomplete::a_file_still_open_for_writing_is_not_offered``
     - ``r/recover_resolve::a_reject_waiting_for_its_drive_is_closed_at_the_next_start``
   * - Disk full
     - ``r/errors::print_refuses_up_front`` (up front),
       ``r/errors::the_space_check_counts_the_original_only_when_it_is_copied``,
       ``r/print::a_staging_failure_leaves_nothing_behind`` (mid-copy)
     - ``r/failures::a_failure_partway_puts_back_the_files_already_moved``
     - ``r/errors::undo_failures_say_where_the_photo_is``,
       ``r/errors::undo_print_failures_leave_it_in_completed``
     - ``r/errors::finish_with_a_full_disk_keeps_waiting``
     - ``p/jobs::a_full_catalog_disk_pauses_importing_until_space_is_freed``
     - covered by the crash sweeps (a write that fails)
   * - Permission denied
     - ``r/print::refuses_before_changing_anything``,
       ``r/errors::print_refuses_up_front``
     - ``r/failures::refuses_before_changing_anything``,
       ``r/failures::a_failure_partway_puts_back_the_files_already_moved``,
       ``r/failures::a_failed_roll_back_needs_attention_and_says_where_each_file_is``
     - ``r/errors::undo_failures_say_where_the_photo_is``,
       ``r/errors::undo_print_failures_leave_it_in_completed``
     - as locked (same failure path)
     - ``p/in_place::in_place_photos_in_an_unreadable_folder_stay``,
       ``p/in_place::in_place_works_in_a_read_only_folder``,
       ``p/sources::an_unplugged_review_folder_is_reported_and_picked_up_again``
     - ``r/recover_cases::a_file_with_another_hash_is_never_touched``
   * - Missing / unplugged folder
     - ``r/print::refuses_before_changing_anything``,
       ``r/errors::print_refuses_up_front``
     - ``r/failures::refuses_before_changing_anything``,
       ``r/errors::a_reject_whose_review_folder_is_gone_is_refused``
     - ``r/failures::undo_fails_clearly_when_the_photo_cannot_go_back``,
       ``r/failures::undo_refuses_to_restore_into_an_output_folder``,
       ``r/errors::undo_print_failures_leave_it_in_completed``
     - ``r/recover_resolve::a_print_whose_original_is_gone_can_be_cancelled``
     - ``p/sources::an_unplugged_review_folder_is_reported_and_picked_up_again``,
       ``p/in_place::in_place_a_photo_moved_out_of_the_folder_leaves_the_catalog``
     - ``r/recover_cases::a_reject_whose_file_is_lost_waits_and_can_be_marked_fixed``
   * - Corrupt / incomplete JPEG
     - ``r/print::refuses_to_print_a_jpeg_without_its_end``
     - n/a (files move as they are)
     - n/a
     - n/a
     - ``p/arrivals::a_settled_corrupt_jpeg_fails_once``,
       ``p/incomplete::a_jpeg_without_its_end_waits_then_fails_as_incomplete``,
       ``p/jobs::failures_are_logged_and_can_be_retried``
     - ``r/recover_resolve::a_torn_staged_copy_of_a_planned_step_is_removed``
   * - Filename collision
     - ``r/print::print_names_continue_past_names_in_use``,
       ``r/print::print_names_skip_names_in_the_journal``,
       ``r/errors::print_and_its_undo_never_overwrite_a_name_in_completed_or_review``
     - ``r/mod::name_collisions_give_every_file_of_the_photo_the_same_new_stem``
     - ``r/mod::undo_renames_on_a_collision_in_review_and_catalogues_the_photo_again``,
       ``r/errors::print_and_its_undo_never_overwrite_a_name_in_completed_or_review``
     - ``r/print_resolve::cancel_leaves_a_replaced_copy_alone``
     - ``p/jobs::rescans_only_queue_new_or_changed_photos_and_skip_duplicates``
     - ``r/recover_cases::a_file_with_another_hash_is_never_touched``
   * - Failed copy or move (incl. across volumes)
     - ``r/print::a_staging_failure_leaves_nothing_behind``,
       ``r/print::refuses_before_changing_anything`` (Staging on another drive)
     - ``r/mod::moves_across_volumes_by_copy_check_and_delete``,
       ``r/failures::a_failed_roll_back_needs_attention_and_says_where_each_file_is``,
       ``r/failures::a_catalog_failure_after_the_move_still_commits``
     - ``r/print_undo::undo_print_refuses_when_the_completed_file_changed``,
       ``r/errors::undo_failures_say_where_the_photo_is``
     - ``r/print_resolve::finish_refuses_when_the_original_changed``,
       ``r/print_resolve::finish_checks_the_original_even_when_every_copy_is_in_print``
     - ``p/jobs::a_photo_changed_after_it_was_found_is_catalogued_as_it_is_now``
     - ``r/recover::recovery_after_a_crash_at_any_write_converges``
   * - Shutdown mid-operation
     - ``r/print_crash::a_crash_at_any_write_of_a_print_or_its_undo_loses_nothing``
     - ``r/crash::a_crash_at_any_write_loses_nothing``,
       ``r/crash::a_crash_while_rolling_back_loses_nothing``
     - both crash sweeps above (undo cases)
     - ``r/recover_resolve::a_crash_while_finishing_or_cancelling_is_settled_at_the_next_start``,
       ``r/recover_resolve::finish_after_an_interrupted_cancel_is_refused``
     - ``p/jobs::resumes_photos_interrupted_by_a_stop``,
       ``p/arrivals::a_scan_leaves_the_files_of_an_open_operation_alone``
     - ``r/recover::recovery_after_a_crash_at_any_write_converges`` (crash
       in recovery too), ``r/recover_cases::recovery_says_what_it_did_once``
   * - Printer consumes copies
     - ``r/recover_cases::an_interrupted_print_never_sends_a_copy_again``
     - n/a
     - ``r/print_undo::undo_print_restores_the_original_and_removes_copies_still_in_print``
       (taken, and being read)
     - ``r/print_resolve::cancel_removes_our_copies_and_reports_those_the_printer_took``,
       ``r/print_resolve::finish_never_sends_again_a_copy_whose_publish_was_not_journaled``
     - n/a (Print is not scanned)
     - ``r/recover_cases::an_interrupted_print_never_sends_a_copy_again``

What the operator sees
----------------------

- **Print, Reject, Undo, Finish, Cancel**: the message of the failed call,
  in the review screen's banner (``routing-message``, ``role="alert"``;
  ``ui/src/lib/library/routing.svelte.ts``, ``routing.test.ts``). A print
  that waits opens the dialog with **Send the remaining** and **Cancel
  print**; a reject or undo whose files are split opens one with **I've
  fixed it**.
- **Startup recovery**: what it did, once, in the same banner
  (``recovery_report``).
- **Settings**: a folder that is missing, read-only, overlapping another,
  or Staging on another drive than Print is refused with *The X folder …
  cannot be used: reason. Choose an existing folder you can write to.*
  (``settings/tests/folders.rs``). Print and Reject check the folders again
  when they run.
- **Review folder unplugged or unreadable**: *Importing paused: the Review
  folder … cannot be read (reason); reconnect its drive or check its
  permissions. Photos already shown stay.* on the review screen
  (``import-paused``, ``App.test.ts``) and in **Activity**; it clears and
  the folder is scanned again once it is back.
- **Corrupt or incomplete JPEG**: listed as failed in **Activity** with
  *Cannot read NAME: reason* or *the JPEG is incomplete*; it is not shown
  for review.

Not covered
-----------

- ``StdFileSystem`` maps ``ERROR_SHARING_VIOLATION``, ``StorageFull`` and
  ``PermissionDenied`` to the reasons above; other OS errors show the OS
  text after the action and file name. Only a real Windows machine shows
  them (Phase 5: test on a clean install and with the printer software).
- A Staging or Completed drive whose free space cannot be read is not
  checked up front; the copy then fails with *the disk is full* and leaves
  Review untouched (``r/print::a_staging_failure_leaves_nothing_behind``).
