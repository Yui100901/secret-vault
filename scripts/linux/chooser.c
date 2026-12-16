// GTK 3 test module, built only on the isolated Wayland runner. Operates the
// real native dialog. No application API, file contents or WebView access.
#include <gtk/gtk.h>

static gboolean choose_fixture(gpointer unused) {
    (void)unused;
    // Mirror the cases in ui.py. Select by absolute path, never by list order.
    static const char *files[] = {
        "05-needs-mapping.csv",
        "01-chromium.csv", "02-edge-like.csv", "03-firefox.csv", "04-aliases.csv",
        "05-needs-mapping.csv",
        "01-chromium.csv", "02-edge-like.csv", "03-firefox.csv", "04-aliases.csv",
        "all.json", "transfer.pvault", "original.svault",
        "before-cancel.svault", "original.svault", "original.svault",
        "before-replace.svault", "original.svault", "quick.png"
    };
    static guint index = 0;
    if (index == G_N_ELEMENTS(files))
        return G_SOURCE_REMOVE;

    GList *windows = gtk_window_list_toplevels();
    for (GList *item = windows; item; item = item->next) {
        if (!GTK_IS_FILE_CHOOSER_DIALOG(item->data) || !gtk_widget_get_mapped(item->data))
            continue;

        // A save response can leave this dialog mapped while GTK checks the
        // destination asynchronously. Never assign it the next fixture.
        if (g_object_get_data(G_OBJECT(item->data), "fixture-confirmed"))
            continue;
        GtkFileChooser *picker = GTK_FILE_CHOOSER(item->data);
        GtkFileChooserAction action = gtk_file_chooser_get_action(picker);
        g_autofree char *path = g_build_filename(g_get_home_dir(), files[index], NULL);
        // The harness pre-stages every input. Outputs always use fresh names.
        gboolean input = g_file_test(path, G_FILE_TEST_IS_REGULAR);
        g_assert(action == (input ? GTK_FILE_CHOOSER_ACTION_OPEN : GTK_FILE_CHOOSER_ACTION_SAVE));
        if (!g_object_get_data(G_OBJECT(picker), "fixture-selected")) {
            if (action == GTK_FILE_CHOOSER_ACTION_SAVE) {
                gtk_file_chooser_set_current_folder(picker, g_get_home_dir());
                gtk_file_chooser_set_current_name(picker, files[index]);
            } else {
                gtk_file_chooser_set_filename(picker, path);
            }
            g_object_set_data(G_OBJECT(picker), "fixture-selected", GINT_TO_POINTER(1));
            g_print("Requested GTK fixture %u\n", index + 1);
        } else {
            // GTK loads directories asynchronously. Only accept a confirmed match.
            g_autofree char *selected = gtk_file_chooser_get_filename(picker);
            if (g_strcmp0(selected, path) == 0) {
                g_object_set_data(G_OBJECT(picker), "fixture-confirmed", GINT_TO_POINTER(1));
                index++;
                g_print("Confirmed GTK fixture %u\n", index);
                gtk_dialog_response(GTK_DIALOG(picker), GTK_RESPONSE_ACCEPT);
            }
        }
        break;
    }
    g_list_free(windows);
    return G_SOURCE_CONTINUE;
}

G_MODULE_EXPORT void gtk_module_init(gint *argc, gchar ***argv) {
    (void)argc;
    (void)argv;
    g_autofree char *parent = g_path_get_dirname(g_get_home_dir());
    g_autofree char *basename = g_path_get_basename(g_get_home_dir());
    if (g_strcmp0(g_getenv("SV_TEST_RUNNER"), "github-hosted") == 0 &&
        g_strcmp0(g_getenv("GITHUB_ACTIONS"), "true") == 0 &&
        g_strcmp0(parent, g_getenv("RUNNER_TEMP")) == 0 &&
        g_str_has_prefix(basename, "linux-ui.")) {
        g_print("Wayland GTK chooser automation ready\n");
        g_timeout_add(250, choose_fixture, NULL);
    }
}
