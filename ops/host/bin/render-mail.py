#!/usr/bin/env python3
"""Render a host-ops report as a multipart/alternative email (plain text + HTML).

Reads JSON on stdin, writes an RFC 5322 message on stdout for `sendmail -t`.

  {"to": "...", "from": "...", "subject": "...", "host": "vps-av1w",
   "status": "ok|warn|fail", "headline": "...", "intro": "...",
   "rows": [{"service": "...", "status": "ok|warn|fail|skip|info|paused",
             "detail": "...", "last_success": "..."}],
   "notes": ["..."], "details_title": "...", "details": "raw text"}

Inline CSS only, no images, fonts or links to external assets, a single
600 px column that shrinks on phones. Python standard library only.
"""
import html
import json
import sys
from datetime import datetime, timedelta, timezone
from email.message import EmailMessage
from email.utils import formatdate, make_msgid

MYT = timezone(timedelta(hours=8))
# status -> (label, ink, background)
STYLE = {
    "ok": ("OK", "#067647", "#dcfae6"),
    "fail": ("FAIL", "#b42318", "#fee4e2"),
    "warn": ("WARN", "#b54708", "#fef0c7"),
    "skip": ("OFF", "#475467", "#f2f4f7"),
    "info": ("INFO", "#175cd3", "#d1e9ff"),
    "paused": ("PAUSED", "#5925dc", "#ebe9fe"),
}
BANNER = {
    "ok": ("All checks passed", "#067647", "#ecfdf3"),
    "warn": ("Needs attention", "#b54708", "#fffaeb"),
    "fail": ("Action needed", "#b42318", "#fef3f2"),
}
FONT = "-apple-system,BlinkMacSystemFont,'Segoe UI',Roboto,Helvetica,Arial,sans-serif"


def esc(value):
    return html.escape(str(value if value is not None else ""), quote=True)


def badge(status):
    label, ink, bg = STYLE.get(status, STYLE["info"])
    return (f'<span style="display:inline-block;padding:2px 8px;border-radius:10px;'
            f'background:{bg};color:{ink};font-size:12px;font-weight:600;'
            f'letter-spacing:.3px;white-space:nowrap;">{label}</span>')


def render(d):
    host = d.get("host") or "server"
    now = datetime.now(MYT)
    when = now.strftime("%a %d %b %Y, %I:%M %p MYT").replace(", 0", ", ")
    rows = d.get("rows") or []
    status = d.get("status")
    if status not in BANNER:
        sts = {r.get("status") for r in rows}
        status = "fail" if "fail" in sts else "warn" if "warn" in sts else "ok"
    btitle, bink, bbg = BANNER[status]
    counts = {k: sum(1 for r in rows if r.get("status") == k) for k in STYLE}
    count_bits = [f"{counts[k]} {STYLE[k][0]}" for k in ("ok", "fail", "warn", "skip", "info", "paused") if counts[k]]

    # ------------------------------------------------------------- plain
    lines = [f"{d.get('headline') or btitle} - {host}", when, ""]
    if d.get("intro"):
        lines += [d["intro"], ""]
    if rows:
        lines.append(f"Status: {btitle}" + (f" ({', '.join(count_bits)})" if count_bits else ""))
        lines.append("")
        for r in rows:
            label = STYLE.get(r.get("status"), STYLE["info"])[0]
            lines.append(f"[{label:<4}] {r.get('service', '')}")
            if r.get("detail"):
                lines.append(f"       {r['detail']}")
            if r.get("last_success"):
                lines.append(f"       last success: {r['last_success']}")
        lines.append("")
    if d.get("notes"):
        lines.append("What to do:")
        lines += [f" - {n}" for n in d["notes"]]
        lines.append("")
    if d.get("details"):
        lines += [d.get("details_title") or "Details", d["details"], ""]
    lines.append(f"Automated message from {host} (host-ops). Please don't reply.")
    plain = "\n".join(lines)

    # -------------------------------------------------------------- html
    td = "padding:9px 8px;border-top:1px solid #eaecf0;vertical-align:top;font-size:14px;line-height:1.4;"
    table = ""
    if rows:
        body = "".join(
            f'<tr><td style="{td}color:#101828;font-weight:600;overflow-wrap:anywhere;">{esc(r.get("service"))}</td>'
            f'<td style="{td}">{badge(r.get("status"))}</td>'
            f'<td style="{td}color:#344054;overflow-wrap:break-word;">{esc(r.get("detail"))}</td>'
            f'<td style="{td}color:#475467;font-size:12px;min-width:64px;">{esc(r.get("last_success") or "-")}</td></tr>'
            for r in rows)
        th = ("padding:8px 8px;text-align:left;font-size:12px;font-weight:600;color:#475467;"
              "text-transform:uppercase;letter-spacing:.4px;background:#f9fafb;")
        table = (
            '<table role="presentation" width="100%" cellpadding="0" cellspacing="0" '
            'style="border:1px solid #eaecf0;border-radius:8px;border-collapse:separate;margin-top:16px;">'
            f'<tr><th style="{th}">Service</th><th style="{th}">Status</th>'
            f'<th style="{th}">Detail</th><th style="{th}">Last success</th></tr>{body}</table>')
    notes = ""
    if d.get("notes"):
        items = "".join(f'<li style="margin:0 0 6px 0;">{esc(n)}</li>' for n in d["notes"])
        notes = ('<div style="margin-top:20px;padding:14px 16px;background:#f9fafb;border-radius:8px;">'
                 '<div style="font-size:13px;font-weight:600;color:#101828;margin-bottom:8px;">What to do</div>'
                 f'<ul style="margin:0;padding-left:18px;font-size:14px;color:#344054;line-height:1.45;">{items}</ul></div>')
    details = ""
    if d.get("details"):
        details = ('<div style="margin-top:20px;">'
                   f'<div style="font-size:13px;font-weight:600;color:#101828;margin-bottom:6px;">{esc(d.get("details_title") or "Details")}</div>'
                   '<pre style="margin:0;padding:12px;background:#101828;color:#e4e7ec;border-radius:8px;'
                   'font-size:12px;line-height:1.45;white-space:pre-wrap;word-break:break-word;'
                   "font-family:ui-monospace,SFMono-Regular,Menlo,Consolas,monospace;\">"
                   f'{esc(d["details"])}</pre></div>')
    intro = (f'<p style="margin:16px 0 0 0;font-size:14px;line-height:1.5;color:#344054;">{esc(d["intro"])}</p>'
             if d.get("intro") else "")
    summary = ", ".join(count_bits)
    page = f"""<!doctype html>
<html><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>{esc(d.get('subject'))}</title></head>
<body style="margin:0;padding:0;background:#f2f4f7;">
<table role="presentation" width="100%" cellpadding="0" cellspacing="0" style="background:#f2f4f7;padding:20px 8px;font-family:{FONT};">
<tr><td align="center">
<table role="presentation" width="100%" cellpadding="0" cellspacing="0" style="max-width:640px;background:#ffffff;border-radius:12px;overflow:hidden;">
<tr><td style="padding:18px 20px;background:#101828;">
  <div style="font-size:12px;color:#98a2b3;letter-spacing:.6px;text-transform:uppercase;">Server monitoring</div>
  <div style="font-size:20px;font-weight:700;color:#ffffff;margin-top:2px;">{esc(host)}</div>
  <div style="font-size:13px;color:#d0d5dd;margin-top:2px;">{esc(when)}</div>
</td></tr>
<tr><td style="padding:16px 20px;background:{bbg};border-bottom:1px solid #eaecf0;">
  <div style="font-size:17px;font-weight:700;color:{bink};">{esc(d.get('headline') or btitle)}</div>
  <div style="font-size:13px;color:{bink};margin-top:2px;">{esc(btitle)}{(' &middot; ' + esc(summary)) if summary else ''}</div>
</td></tr>
<tr><td style="padding:4px 14px 22px 14px;">{intro}{table}{notes}{details}</td></tr>
<tr><td style="padding:12px 20px;background:#f9fafb;font-size:12px;color:#667085;border-top:1px solid #eaecf0;">
  Automated message from {esc(host)} (host-ops). Please don't reply.
</td></tr>
</table></td></tr></table></body></html>"""

    msg = EmailMessage()
    msg["To"] = d["to"]
    if d.get("from"):
        msg["From"] = d["from"]
    msg["Subject"] = d.get("subject") or btitle
    msg["Date"] = formatdate(localtime=False)
    msg["Message-ID"] = make_msgid(domain=host)
    msg["Auto-Submitted"] = "auto-generated"
    msg.set_content(plain)
    msg.add_alternative(page, subtype="html")
    return msg.as_string()


if __name__ == "__main__":
    sys.stdout.write(render(json.load(sys.stdin)))
