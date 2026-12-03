/* Web process extension for Nothing.
 *
 * WebKitGTK only lets a web process extension change outgoing requests, so
 * this small extension adds the privacy signal headers the user turned on:
 *   Sec-GPC: 1  (Global Privacy Control)
 *   DNT: 1      (Do Not Track)
 * Each is a separate setting. The browser passes the initial state as a
 * "(bb)" tuple (GPC, DNT) when a web process starts and sends
 * "nothing.privacy-signals" messages with the same tuple when it changes.
 *
 * It is linked without the WebKit libraries: the web process that loads it
 * already has them, so their symbols resolve at load time. */
#include <webkit/webkit-web-process-extension.h>

static gboolean send_gpc = FALSE;
static gboolean send_dnt = FALSE;

static void
read_flags (GVariant *flags)
{
  if (flags != NULL && g_variant_is_of_type (flags, G_VARIANT_TYPE ("(bb)")))
    g_variant_get (flags, "(bb)", &send_gpc, &send_dnt);
}

static gboolean
send_request (WebKitWebPage *page, WebKitURIRequest *request,
              WebKitURIResponse *redirected, gpointer data)
{
  (void) page;
  (void) redirected;
  (void) data;
  if (!send_gpc && !send_dnt)
    return FALSE;
  const char *uri = webkit_uri_request_get_uri (request);
  if (uri == NULL
      || !(g_str_has_prefix (uri, "http://") || g_str_has_prefix (uri, "https://")))
    return FALSE;
  SoupMessageHeaders *headers = webkit_uri_request_get_http_headers (request);
  if (headers != NULL)
    {
      if (send_gpc)
        soup_message_headers_replace (headers, "Sec-GPC", "1");
      if (send_dnt)
        soup_message_headers_replace (headers, "DNT", "1");
    }
  return FALSE;
}

static gboolean
message_received (WebKitWebPage *page, WebKitUserMessage *message, gpointer data)
{
  (void) page;
  (void) data;
  if (g_strcmp0 (webkit_user_message_get_name (message), "nothing.privacy-signals") != 0)
    return FALSE;
  read_flags (webkit_user_message_get_parameters (message));
  webkit_user_message_send_reply (message,
                                  webkit_user_message_new ("nothing.privacy-signals", NULL));
  return TRUE;
}

static void
page_created (WebKitWebProcessExtension *extension, WebKitWebPage *page, gpointer data)
{
  (void) extension;
  (void) data;
  g_signal_connect (page, "send-request", G_CALLBACK (send_request), NULL);
  g_signal_connect (page, "user-message-received", G_CALLBACK (message_received), NULL);
}

G_MODULE_EXPORT void
webkit_web_process_extension_initialize_with_user_data (WebKitWebProcessExtension *extension,
                                                        GVariant *user_data)
{
  read_flags (user_data);
  g_signal_connect (extension, "page-created", G_CALLBACK (page_created), NULL);
}
