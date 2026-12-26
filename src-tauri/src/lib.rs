//! Data Studio: the Tauri application layer. Format work lives in `studio-formats`; this crate owns
//! commands, state, jobs and events.

#[cfg(test)]
mod browser_args;
mod checks;
pub mod cli;
mod commands;
mod drag_out;
mod edition;
mod error;
mod file_io;
mod fits;
mod folder;
mod game_view;
// `find_generation` (and `GenerationSource`) serve a later feature; until it lands only their tests use them.
#[cfg_attr(not(test), allow(dead_code))]
mod grade_names;
mod guard;
mod hard_links;
mod jobs;
mod labels;
mod legacy;
mod logging;
mod npc_ini;
mod npc_numbers;
mod own_names;
mod prefs;
mod process;
mod procs;
mod project;
mod self_test;
mod server_maps;
mod state;
mod table_history;
mod table_journal;
mod table_views;
#[cfg(test)]
mod test_support;
mod turns;
mod undo_group;
mod versioned_file;
mod window_place;

use commands::{
    archive, batch_preview, game_view as game_view_cmd, legacy_open, map_rows, models, name_text,
    prefs as prefs_cmd, project as project_cmd, server_maps as maps_cmd, sounds, system,
    table_assets, table_backups, table_files, table_format, table_views as views_cmd, tables,
    textures,
};
use tauri::Manager;

/// The program's configuration and its page, as it was built: the studio's, and the self-test's window's
/// (self_test.rs), from the one place the page is built into.
pub(crate) fn context() -> tauri::Context {
    tauri::generate_context!()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    logging::init();
    let settings = match prefs::config_dir() {
        Ok(dir) => Some(dir),
        Err(e) => {
            tracing::warn!("the settings folder is not known: {}", e.message);
            None
        }
    };
    let mut state = state::AppState::default();
    state.settings = settings;
    state.profile = std::env::var_os("LOCALAPPDATA")
        .filter(|value| !value.is_empty())
        .map(std::path::PathBuf::from);
    // The folders writing jobs hold are noted where every studio of this Windows account sees them; only the
    // studio gives that folder, so no test writes into the user's profile.
    if let Some(profile) = &state.profile {
        studio_formats::archive::folder_write::FolderLock::note_holds_in(
            profile.join(edition::NAME).join("held"),
        );
    }
    // The.sah or.patch a double click started the studio with, for the window to open once.
    let launched =
        cli::launch_file(&std::env::args_os().skip(1).collect::<Vec<_>>()).and_then(Result::ok);
    let result = tauri::Builder::default()
        .manage(legacy::associate::Launched::new(launched))
        .manage(state)
        // The copies opened outside the studio, cleared at exit.
        .manage(legacy::outside::Outside::in_temp())
        // The files dragged out of a list, written to the temporary folder first.
        .manage(drag_out::DragOut::in_temp())
        .setup(|app| {
            // First: the window is hidden until then, whatever the rest of the start does.
            if let Some(window) = app.get_webview_window("main") {
                window_place::restore(&window);
            }
            logging::attach(app.handle().clone());
            app.manage(game_view_cmd::service(app.handle().clone()));
            let dragged = app.state::<drag_out::DragOut>().root().to_path_buf();
            std::thread::spawn(move || {
                loop {
                    drag_out::clear(&dragged);
                    std::thread::sleep(drag_out::LOOK_EVERY);
                }
            });
            tracing::info!("{} {} started", edition::NAME, edition::build().words());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            project_cmd::project_open,
            project_cmd::project_keep_client,
            project_cmd::project_set_episode,
            project_cmd::project_code_pages,
            project_cmd::project_current,
            project_cmd::project_close,
            project_cmd::project_recent,
            archive::archive_close,
            archive::archive_entries,
            archive::archive_entry_detail,
            archive::archive_entry_bytes,
            archive::archive_extract,
            archive::job_cancel,
            drag_out::drag_out_prepare,
            drag_out::drag_out_start,
            drag_out::drag_out_copy,
            drag_out::drag_out_forget,
            legacy_open::legacy_open,
            legacy_open::legacy_places,
            legacy_open::legacy_tree,
            legacy_open::legacy_folder,
            legacy::find_records::legacy_find_records,
            legacy::extract::legacy_extract,
            legacy::extract::legacy_open_folder,
            legacy::extracted::legacy_kept,
            legacy::extracted::legacy_put_back,
            legacy::extracted::legacy_refresh,
            legacy::associate::legacy_associate_set,
            legacy::associate::legacy_associate_get,
            legacy::associate::legacy_launched,
            legacy::icon_sheet::legacy_icon_replace,
            legacy::icon_sheet::legacy_icon_from_view,
            legacy::icon_sheet::legacy_icon_export,
            legacy::view_png::legacy_view_png,
            legacy::own_format::legacy_texture_replace,
            legacy::own_format::legacy_texture_save,
            legacy::own_format::legacy_texture_save_as,
            legacy::own_format::legacy_sound_replace,
            legacy::own_format::legacy_sound_listen,
            legacy::own_format::legacy_sound_shape,
            legacy::own_format::legacy_sound_levels,
            legacy::own_format::legacy_sound_save,
            // Meshes into new files,.MLX sets, a row's files renamed with it.
            legacy::convert::legacy_mesh_save_as,
            legacy::scene_doc::cmd::scene_new,
            legacy::scene_doc::cmd::scene_open,
            legacy::scene_doc::cmd::scene_view,
            legacy::scene_doc::cmd::scene_step,
            legacy::scene_doc::cmd::scene_would_stand,
            legacy::scene_doc::cmd::scene_edit_seen,
            legacy::scene_doc::cmd::scene_mesh_check,
            legacy::scene_doc::cmd::scene_add_file,
            legacy::scene_doc::cmd::scene_undo,
            legacy::scene_doc::cmd::scene_redo,
            legacy::scene_doc::cmd::scene_go,
            legacy::scene_doc::cmd::scene_checkpoint,
            legacy::scene_doc::cmd::scene_restore,
            legacy::scene_doc::cmd::scene_checkpoint_drop,
            legacy::scene_doc::cmd::scene_mesh,
            legacy::scene_doc::cmd::scene_built,
            legacy::scene_doc::cmd::scene_built_seen,
            legacy::scene_doc::cmd::scene_export_seen,
            legacy::scene_doc::cmd::scene_export,
            legacy::scene_link::scene_link,
            legacy::scene_doc::cmd::scene_save,
            legacy::scene_doc::cmd::scene_save_as,
            legacy::scene_doc::cmd::scene_ref_add,
            legacy::scene_doc::cmd::scene_refs_found,
            legacy::scene_doc::cmd::scene_ref_picture,
            legacy::scene_doc::cmd::scene_close,
            legacy::scene_doc::cmd::scene_kept,
            legacy::scene_doc::cmd::scene_kept_open,
            legacy::scene_doc::cmd::scene_kept_discard,
            legacy::mesh_doc::mesh_doc_open,
            legacy::mesh_doc::mesh_doc_view,
            legacy::mesh_doc::mesh_doc_look,
            legacy::mesh_doc::mesh_doc_preview,
            legacy::mesh_doc::mesh_doc_apply,
            legacy::mesh_doc::mesh_doc_undo,
            legacy::mesh_doc::mesh_doc_redo,
            legacy::mesh_doc::mesh_doc_start_over,
            legacy::mesh_doc::mesh_doc_stage,
            legacy::mesh_doc::mesh_doc_replace_from,
            legacy::mesh_doc::mesh_doc_save_as,
            legacy::mesh_doc::mesh_doc_release,
            legacy::mesh_doc::editing::mesh_doc_edit,
            legacy::mesh_doc::editing::mesh_doc_edit_seen,
            legacy::mesh_doc::editing::mesh_doc_check,
            legacy::mesh_doc::editing::mesh_doc_mesh,
            legacy::mesh_doc::keep::mesh_doc_bring_back,
            legacy::mesh_doc::keep::mesh_doc_discard_kept,
            legacy::mesh_doc::keep::mesh_doc_save_project,
            legacy::mesh_doc::keep::mesh_doc_load_project,
            legacy::paint_doc::paint_doc_open,
            legacy::paint_doc::paint_doc_view,
            legacy::paint_doc::paint_doc_pixels,
            legacy::paint_doc::paint_doc_stroke,
            legacy::paint_doc::paint_doc_undo,
            legacy::paint_doc::paint_doc_redo,
            legacy::paint_doc::paint_doc_start_over,
            legacy::paint_doc::paint_doc_stage,
            legacy::paint_doc::paint_doc_save_as,
            legacy::paint_doc::paint_doc_release,
            legacy::paint_doc::keep::paint_doc_bring_back,
            legacy::paint_doc::keep::paint_doc_discard_kept,
            legacy::clip_doc::clip_doc_open,
            legacy::clip_doc::clip_doc_view,
            legacy::clip_doc::clip_doc_step,
            legacy::clip_doc::clip_doc_span_seen,
            legacy::clip_doc::clip_doc_undo,
            legacy::clip_doc::clip_doc_redo,
            legacy::clip_doc::clip_doc_start_over,
            legacy::clip_doc::clip_doc_stage,
            legacy::clip_doc::clip_doc_save_as,
            legacy::clip_doc::clip_doc_release,
            legacy::clip_doc::keep::clip_doc_left,
            legacy::clip_doc::keep::clip_doc_bring_back,
            legacy::clip_doc::keep::clip_doc_discard_kept,
            legacy::docs_close::asset_docs_unsaved,
            legacy::docs_close::asset_docs_discard_unsaved,
            legacy::convert::legacy_mlx_open,
            legacy::convert::legacy_mlx_target,
            legacy::convert::legacy_mlx_save,
            legacy::file_format::file_format_menu,
            legacy::file_format::file_format_switch,
            legacy::file_format::file_format_lacking,
            legacy::glb::legacy_glb_export,
            legacy::glb_replace::legacy_glb_replace,
            legacy::convert::legacy_file_users,
            legacy::row_files::legacy_row_files,
            legacy::row_files::legacy_rename_row_files,
            legacy::setup::legacy_setup,
            legacy::setup::legacy_client_show,
            legacy::setup::legacy_setup_server,
            legacy::setup::legacy_setup_drop,
            legacy::setup::legacy_setup_unlink,
            legacy::tables::legacy_client_tables,
            legacy::translations::legacy_translations,
            legacy::translate::legacy_text_sheet,
            legacy::translate::legacy_text_sheet_check,
            legacy::translate::legacy_text_sheet_apply,
            legacy::spk_copy::legacy_spk_compare,
            legacy::spk_copy::legacy_spk_compare_cancel,
            legacy::spk_copy::legacy_spk_save_copy,
            legacy::translations::legacy_translation_rows,
            legacy::check::legacy_check_client,
            legacy::evidence::legacy_client_evidence,
            legacy::profiles::profiles_list,
            legacy::profiles::profiles_import,
            legacy::profiles::profiles_export,
            legacy::profiles::profiles_remove,
            legacy::profiles::legacy_client_profile,
            legacy::profiles::legacy_set_client_profile,
            checks::links::links_check_client,
            checks::used::legacy_item_used,
            checks::graph::legacy_graph_build,
            checks::graph::legacy_graph_state,
            checks::graph::legacy_uses,
            checks::graph::legacy_impact,
            checks::graph::legacy_find_text,
            checks::graph::legacy_rows_records,
            checks::graph::legacy_record_rows,
            checks::graph::legacy_impact_of,
            checks::graph::legacy_record_files,
            checks::graph::legacy_file_named_by,
            checks::graph::legacy_record_maps,
            checks::graph::legacy_map_names,
            checks::graph::legacy_record_texts,
            checks::guard::table_change_impact,
            checks::repair::legacy_repair_plan,
            checks::repair::legacy_repair_missing,
            checks::repair::table_repoint_plan,
            checks::repair::table_repoint_many,
            checks::links::link_row_is,
            checks::effect_users::effect_users,
            checks::files::files_check_client,
            checks::rules::rules_check_client,
            legacy::compare::legacy_compare_clients,
            legacy::compare::legacy_compare_still,
            grade_names::grade_names,
            grade_names::grade_names_put,
            own_names::own_names,
            own_names::own_names_put,
            own_names::own_names_export,
            own_names::own_names_import,
            commands::monster_ex::monster_ex_script,
            commands::monster_ex::monster_ex_compare,
            commands::monster_ex::monster_ex_take,
            commands::monster_ex::monster_ex_make,
            commands::monster_ex::monster_ex_from_server,
            commands::legacy_db::legacy_db_connect,
            commands::legacy_db::legacy_db_disconnect,
            commands::legacy_db::legacy_db_writing,
            commands::legacy_db::legacy_db_tables,
            commands::legacy_db::legacy_db_browse,
            commands::legacy_db::legacy_db_compare,
            commands::legacy_db::legacy_db_beside,
            commands::legacy_db::legacy_db_marks,
            commands::legacy_db::legacy_db_values,
            commands::legacy_db::legacy_db_import,
            commands::legacy_db::legacy_db_plan,
            commands::legacy_db::legacy_db_save,
            commands::legacy_db::legacy_db_plan_script,
            commands::legacy_db::legacy_review_plan,
            commands::legacy_db::legacy_review_apply,
            commands::legacy_db::legacy_review_verify,
            commands::legacy_db::legacy_server_typed_keep,
            commands::legacy_db::legacy_server_typed_found,
            commands::legacy_db::legacy_db_export,
            commands::legacy_db::legacy_db_dump_info,
            commands::legacy_db::legacy_db_dump_changes,
            commands::legacy_db::legacy_db_dump,
            commands::legacy_db::legacy_db_dump_stop,
            commands::legacy_db::legacy_db_monster,
            commands::legacy_db::legacy_db_mob_of,
            commands::legacy_db::legacy_db_monster_plan,
            commands::legacy_db::legacy_db_monster_save,
            commands::legacy_db::legacy_db_skill,
            commands::legacy_db::legacy_db_skill_plan,
            commands::legacy_db::legacy_db_skill_save,
            commands::legacy_db::legacy_db_grades,
            commands::legacy_db::legacy_db_droppers,
            commands::legacy_db::legacy_db_set_grade,
            commands::legacy_sdata::legacy_sdata,
            commands::legacy_models::legacy_model_open,
            commands::legacy_models::legacy_model_collision,
            commands::legacy_models::legacy_model_alpha,
            commands::legacy_models::legacy_model_frame,
            commands::legacy_models::legacy_model_reshow,
            commands::legacy_models::legacy_model_frames,
            commands::legacy_models::legacy_model_text,
            commands::legacy_models::legacy_model_texture,
            commands::legacy_models::legacy_effect_open,
            commands::effect_edit::effect_values,
            commands::effect_edit::effect_save,
            commands::effect_edit::effect_texture,
            commands::legacy_maps::legacy_map_open,
            commands::legacy_maps::legacy_map_terrain,
            commands::legacy_map_draw::legacy_map_ground_textures,
            commands::legacy_map_draw::legacy_map_details,
            commands::legacy_map_draw::legacy_map_pictures,
            commands::legacy_map_draw::legacy_map_files,
            commands::legacy_art::legacy_art_use,
            commands::legacy_art::legacy_art_maps,
            commands::legacy_art::legacy_art_sequences,
            commands::legacy_art::legacy_art_hashes,
            commands::legacy_art_textures::legacy_art_missing_textures,
            commands::legacy_art_textures::legacy_art_depends,
            commands::legacy_art_map::legacy_art_map_depends,
            commands::legacy_assets::legacy_assets,
            commands::legacy_map_draw::legacy_map_creatures,
            legacy::map_edit::legacy_map_edit,
            legacy::map_edit::legacy_map_save,
            legacy::map_edit::legacy_map_step_back,
            legacy::map_edit::legacy_map_history_held,
            legacy::map_edit::legacy_map_target_free,
            legacy::map_edit::left::legacy_map_save_left,
            legacy::map_edit::legacy_map_heights_out,
            legacy::map_edit::ground::legacy_map_ground_edit,
            legacy::map_edit::cover::legacy_map_coverage,
            legacy::map_edit::cover::legacy_map_lights,
            legacy::map_edit::cover::legacy_map_bake_save,
            legacy::map_edit_dungeon::legacy_dungeon_edit,
            legacy::map_edit_dungeon::legacy_dungeon_save,
            legacy::map_edit_dungeon_draft::legacy_dungeon_draft,
            legacy::map_edit_dungeon_draft::legacy_dungeon_draft_put,
            legacy::map_edit_dungeon_floor::legacy_dungeon_floors,
            legacy::map_edit_dungeon_floor::legacy_dungeon_minimap,
            legacy::map_edit_dungeon_floor::legacy_dungeon_minimap_save,
            legacy::map_edit::water::legacy_water_info,
            commands::legacy_stage::legacy_table_model,
            commands::legacy_stage::legacy_model_open_parts,
            commands::legacy_stage::legacy_model_reshow_parts,
            commands::legacy_stage::legacy_icon_atlas,
            legacy::faces::legacy_npc_faces,
            legacy::route::pages::table_page_advice,
            legacy::route::pages::table_pages_since,
            legacy::route::pages::table_put_pages,
            legacy::route::pages::table_set_pages,
            legacy::route::pages::table_reset_pages,
            legacy::route::pages::legacy_table_page_set,
            legacy::route::page_of::legacy_client_page,
            legacy::route::page_of::legacy_client_page_set,
            legacy::faces::legacy_npc_face,
            commands::legacy_stage::legacy_model_pose_parts,
            commands::legacy_stage::legacy_model_clip_poses,
            commands::legacy_stage::legacy_clip_open,
            commands::legacy_stage::legacy_clip_reshow,
            commands::model_choices::legacy_model_choices,
            commands::model_choices::legacy_skin_model_set,
            commands::legacy_build::legacy_rebuild,
            commands::legacy_build::legacy_build,
            commands::legacy_build::legacy_new_client,
            commands::legacy_patch::legacy_patch_plan,
            commands::legacy_patch::legacy_patch_make,
            commands::legacy_patch::legacy_patch_open,
            commands::legacy_patch::legacy_patch_apply,
            commands::legacy_patch::legacy_patch_show,
            commands::legacy_edit::legacy_changes,
            commands::legacy_edit::legacy_listed_entries,
            commands::legacy_edit::legacy_import_plan,
            commands::legacy_edit::legacy_import,
            commands::legacy_edit::legacy_replace,
            commands::legacy_edit::legacy_rename,
            commands::legacy_edit::legacy_delete,
            commands::legacy_edit::legacy_create_folder,
            commands::legacy_edit::legacy_undo,
            commands::legacy_edit::legacy_save,
            commands::legacy_exact::legacy_exact_format,
            commands::legacy_text::legacy_root_files,
            commands::legacy_text::legacy_text_open,
            commands::legacy_text::legacy_text_save,
            commands::legacy_text::legacy_hex_page,
            commands::legacy_server::legacy_server_files,
            commands::legacy_server::legacy_server_table,
            commands::legacy_svmap::legacy_map_world,
            commands::legacy_svmap::legacy_map_sources,
            commands::legacy_svmap::legacy_map_list,
            legacy::pairs::legacy_pair_open,
            legacy::pairs::legacy_pair_view,
            legacy::pairs::legacy_pair_set,
            legacy::pairs::legacy_pair_use,
            legacy::pairs::legacy_pair_save,
            legacy::pairs::legacy_pair_renew,
            legacy::pairs::legacy_pair_close,
            legacy::pairs_review::legacy_pair_review,
            legacy::pairs_review::legacy_pair_review_save,
            legacy::pairs::legacy_map_client,
            commands::legacy_outside::legacy_outside_open,
            commands::legacy_outside::legacy_outside_offers,
            commands::legacy_outside::legacy_outside_take,
            commands::legacy_outside::legacy_outside_decline,
            tables::table_open,
            tables::table_info,
            tables::table_view,
            tables::table_copy,
            tables::table_paste,
            tables::table_copy_records,
            tables::table_paste_records,
            tables::table_rows,
            tables::table_positions,
            tables::table_find,
            tables::table_clear,
            tables::table_set,
            tables::table_batch,
            batch_preview::table_batch_preview,
            batch_preview::table_batch_many,
            commands::scale::table_scale_preview,
            commands::scale::table_scale,
            commands::scale::table_scale_rows,
            commands::scale::scale_map_monsters,
            commands::scale::scale_first_monster,
            commands::clone::table_clone_preview,
            commands::clone::table_clone_skin_offer,
            commands::clone::table_clone_icon_offer,
            commands::clone::table_clone,
            npc_numbers::npc_numbers_plan,
            npc_numbers::npc_numbers_apply,
            name_text::table_name_in_draft,
            name_text::table_name_in_text,
            name_text::table_name_in_text_plan,
            tables::table_set_ref,
            tables::table_ref_values,
            tables::table_ref_target,
            tables::table_row_named,
            tables::table_quest_links,
            tables::table_set_fields,
            tables::table_draft,
            tables::table_insert_row,
            tables::table_next_number,
            tables::table_new_row_plan,
            commands::new_row_check::table_new_row_check,
            tables::table_create_row,
            tables::table_template,
            commands::template_over::table_template_over_preview,
            commands::template_over::table_template_over,
            tables::table_remove_rows,
            map_rows::table_edit_rows,
            map_rows::table_keys_named,
            tables::table_undo,
            tables::table_redo,
            tables::table_steps,
            tables::table_changes,
            tables::table_saved_row,
            tables::table_revert,
            tables::table_validate,
            prefs_cmd::prefs_get,
            prefs_cmd::prefs_set_table_auto_save,
            prefs_cmd::prefs_set_live_game_pc,
            prefs_cmd::prefs_set_history_mb,
            prefs_cmd::prefs_set_sah_keys,
            prefs_cmd::prefs_set_spk_key,
            prefs_cmd::prefs_set_sah_recipes,
            prefs_cmd::sah_recipe_read,
            prefs_cmd::sah_recipe_write,
            prefs_cmd::sah_help,
            crate::commands::sah_owner::sah_recipe_check,
            crate::commands::sah_owner::sah_recipe_text,
            crate::commands::sah_owner::sah_inspect,
            crate::commands::sah_owner::sah_profile_read,
            crate::commands::sah_owner::sah_profile_write,
            crate::commands::sah_owner::sah_owner_confirm,
            crate::commands::sah_owner::sah_owner_label,
            views_cmd::table_views,
            views_cmd::table_views_put,
            views_cmd::table_views_delete,
            views_cmd::table_views_activate,
            tables::table_stage,
            tables::table_stage_only,
            tables::table_close,
            table_journal::table_journal_found,
            table_journal::table_journals_left,
            table_journal::table_journal_recover,
            table_journal::table_journal_drop,
            table_history::table_history,
            table_history::table_history_keep,
            table_history::table_history_look,
            table_history::table_history_restore,
            table_history::table_history_remove,
            table_journal::table_journal_retry,
            table_journal::table_typed_keep,
            table_journal::table_typed_found,
            table_journal::table_typed_drop,
            edition::studio_build,
            tables::table_export,
            tables::table_import_plan,
            tables::table_import,
            tables::table_set_code_page,
            // The icon picker of a legacy Item, Skill or Cash table reads only the open table: both editions.
            table_assets::table_icon_choices,
            tables::table_file_names,
            tables::table_read_names,
            tables::table_add_file_name,
            commands::grades::item_grades,
            commands::grades::client_grade_bags,
            commands::grades::item_grades_set,
            maps_cmd::server_map_view,
            maps_cmd::server_map_walls,
            maps_cmd::server_map_paint,
            maps_cmd::server_map_player_walls,
            maps_cmd::server_map_reach,
            maps_cmd::server_map_pockets,
            maps_cmd::server_map_values,
            table_files::table_open_file,
            table_files::table_save_file,
            table_backups::table_backups,
            commands::compare::table_compare_start,
            commands::compare::table_compare,
            commands::compare::table_compare_use,
            commands::compare::table_compare_stop,
            table_backups::table_put_back,
            commands::world_store::world_history,
            commands::world_store::world_record,
            commands::world_store::world_compare,
            commands::world_store::world_bring_back,
            commands::world_store::world_take_back,
            commands::world_store::world_snapshot,
            commands::world_store::world_snapshot_name,
            commands::world_store::world_problems,
            commands::world_store::world_notes,
            commands::world_store::world_note_add,
            commands::world_store::world_note_set,
            commands::world_store::world_outline,
            commands::world_store::world_outline_set,
            commands::world_store::world_kept,
            commands::world_store::world_trim,
            commands::world_unsaved::world_unsaved,
            commands::world_unsaved::world_unsaved_keep_client,
            commands::world_unsaved::world_unsaved_keep_server,
            commands::world_unsaved::world_unsaved_drop,
            commands::world_unsaved::world_unsaved_back_server,
            commands::world_unsaved::world_unsaved_list,
            commands::world_proof::world_diff,
            commands::world_proof::world_diff_with,
            commands::world_proof::world_spots,
            commands::world_proof::world_spot_add,
            commands::world_proof::world_spot_remove,
            commands::world_proof::world_walked,
            commands::world_proof::world_walked_now,
            commands::world_proof::world_walked_list,
            commands::world_clip::world_clip,
            commands::world_clip::world_clip_set,
            commands::world_stamps::world_stamps,
            commands::world_stamps::world_stamp_save,
            commands::world_stamps::world_stamp_set,
            commands::world_stamps::world_linked,
            commands::world_stamps::world_linked_put,
            commands::world_stamps::world_linked_remove,
            commands::world_stamps::world_model_import,
            commands::world_proposals::world_proposals,
            commands::world_proposals::world_proposal_done,
            table_files::table_save_copy,
            table_format::table_format_targets,
            table_format::table_change_format,
            table_format::table_format_undo,
            table_format::switch::table_format_menu,
            table_format::switch::table_switch_format,
            table_format::switch::table_format_warning,
            textures::texture_open,
            textures::texture_open_file,
            textures::texture_info,
            textures::texture_level,
            textures::texture_peek,
            textures::texture_clear_replacement,
            textures::texture_export,
            commands::texture_format::texture_formats,
            commands::texture_format::texture_set_format,
            textures::texture_close,
            sounds::sound_open,
            sounds::sound_info,
            sounds::sound_audio,
            sounds::sound_to_pcm,
            sounds::sound_clear_replacement,
            sounds::sound_export,
            sounds::sound_close,
            models::model_frame,
            models::model_texture,
            models::model_pose,
            models::model_close,
            system::dialog_save_file,
            system::dialog_pick_folder,
            system::dialog_pick_file,
            system::dialog_pick_files,
            system::logs_recent,
            game_view_cmd::game_view_start,
            game_view_cmd::game_view_file,
            game_view_cmd::game_view_edits,
            game_view_cmd::game_view_place,
            game_view_cmd::game_view_camera,
            game_view_cmd::game_view_look,
            game_view_cmd::game_view_pick,
            game_view_cmd::game_view_actors,
            game_view_cmd::game_view_actor_source,
            game_view_cmd::game_view_actor_walls,
            game_view_cmd::game_view_save,
            game_view_cmd::game_view_stop,
            game_view_cmd::game_view_backdrop,
            game_view_cmd::game_view_info,
        ])
        .build(context());
    let app = match result {
        Ok(app) => app,
        Err(e) => {
            tracing::error!("{} stopped: {e}", edition::NAME);
            std::process::exit(1);
        }
    };
    app.run(|handle, event| {
        if let tauri::RunEvent::WindowEvent { event, .. } = &event {
            window_place::follow(handle, event);
        }
        if let tauri::RunEvent::Exit = event {
            window_place::keep(handle);
            if let Some(state) = handle.try_state::<state::AppState>() {
                state.journals.close_saved(&state);
                legacy::docs_close::close(&state);
            }
            // The managed Service is never dropped, so the view tool is stopped here and its temporary
            // files (a stand-in pair, an edits' world file) go with it.
            if let Some(view) = handle.try_state::<game_view::service::Service>() {
                view.stop();
            }
            let pids: Vec<u32> = handle
                .state::<state::AppState>()
                .children()
                .values()
                .copied()
                .collect();
            for pid in pids {
                tracing::info!("stopping process tree {pid} on exit");
                process::kill_tree(pid);
            }
            handle.state::<drag_out::DragOut>().end();
            legacy::outside::clear(
                &handle.state::<state::AppState>(),
                &handle.state::<legacy::outside::Outside>(),
            );
            // The open database connections close with the studio.
            legacy::db::close_all();
        }
    });
}
