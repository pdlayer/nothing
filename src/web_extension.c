/* Web process extension for Nothing.
 *
 * WebKitGTK only lets a web process extension change outgoing requests, so
 * this small extension adds the privacy signal headers when the setting is on:
 *   Sec-GPC: 1  (Global Privacy Control)
 *   DNT: 1      (Do Not Track)
 * The browser passes the initial state when a web process starts and sends
 * "nothing.privacy-signals" messages to running pages when it changes.
 *
 * It is linked without the WebKit libraries: the web process that loads it
 * already has them, so their symbols resolve at load time. */
#include <webkit/webkit-web-process-extension.h>

static gboolean privacy_signals = FALSE;

static gboolean
send_request (WebKitWebPage *page, WebKitURIRequest *request,
              WebKitURIResponse *redirected, gpointer data)
{
  (void) page;
  (void) redirected;
  (void) data;
  if (!privacy_signals)
    return FALSE;
  const char *uri = webkit_uri_request_get_uri (request);
  if (uri == NULL
      || !(g_str_has_prefix (uri, "http://") || g_str_has_prefix (uri, "https://")))
    return FALSE;
  SoupMessageHeaders *headers = webkit_uri_request_get_http_headers (request);
  if (headers != NULL)
    {
      soup_message_headers_replace (headers, "Sec-GPC", "1");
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
  GVariant *parameters = webkit_user_message_get_parameters (message);
  if (parameters != NULL && g_variant_is_of_type (parameters, G_VARIANT_TYPE_BOOLEAN))
    privacy_signals = g_variant_get_boolean (parameters);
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
  if (user_data != NULL && g_variant_is_of_type (user_data, G_VARIANT_TYPE_BOOLEAN))
    privacy_signals = g_variant_get_boolean (user_data);
  g_signal_connect (extension, "page-created", G_CALLBACK (page_created), NULL);
}
