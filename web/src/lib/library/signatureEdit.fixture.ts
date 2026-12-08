/**
 * A signature as people really have them (an email-builder export): a table layout, fonts and colours
 * set inline and with `<font>`, a link and a picture. Editing it in place must change only its text.
 */
export const STYLED_SIGNATURE =
  '<table cellpadding="0" cellspacing="0" style="border-collapse:collapse;font-family:Georgia,serif">' +
  '<tbody><tr>' +
  '<td style="padding:0 12px 0 0;vertical-align:top"><img src="data:image/gif;base64,R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAEAAAIBRAA7" alt="Logo" width="40" height="40"></td>' +
  '<td style="border-left:2px solid #c0392b;padding:0 0 0 12px">' +
  '<p style="margin:0;font-size:16px;font-weight:bold;color:#2c3e50">Ada Lovelace</p>' +
  '<p style="margin:0;font-size:12px"><font face="Courier New" color="#7f8c8d">Lead Engineer</font> · <i>Analytical Engines</i></p>' +
  '<p style="margin:0;font-size:12px"><a href="https://example.com/" style="color:#c0392b;text-decoration:none">example.com</a></p>' +
  '</td>' +
  '</tr></tbody></table>';
