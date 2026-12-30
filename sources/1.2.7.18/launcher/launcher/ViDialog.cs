using System;
using System.Drawing;
using System.Runtime.InteropServices;
using System.Windows.Forms;

internal static class ViDialog
{
    internal static readonly Color WindowColor = Color.FromArgb(69, 36, 86);
    private static readonly Color Field = Color.FromArgb(105, 60, 117);
    private static readonly Color Hover = Color.FromArgb(143, 102, 151);
    private static readonly Color Accent = Color.FromArgb(253, 116, 175);
    private static readonly Color AccentInk = Color.FromArgb(36, 0, 56);

    [DllImport("dwmapi.dll")]
    private static extern int DwmSetWindowAttribute(IntPtr window, int attribute, ref int value, int size);

    internal static bool ApplyCaptionTheme(IntPtr window)
    {
        if (SystemInformation.HighContrast) return false;
        const int useImmersiveDarkMode = 20, earlyImmersiveDarkMode = 19, captionColor = 35, textColor = 36;
        int dark = 1, caption = ColorTranslator.ToWin32(WindowColor), text = ColorTranslator.ToWin32(Color.White);
        try {
            if (DwmSetWindowAttribute(window, useImmersiveDarkMode, ref dark, sizeof(int)) != 0)
                DwmSetWindowAttribute(window, earlyImmersiveDarkMode, ref dark, sizeof(int));
            return DwmSetWindowAttribute(window, captionColor, ref caption, sizeof(int)) == 0
                && DwmSetWindowAttribute(window, textColor, ref text, sizeof(int)) == 0;
        } catch (DllNotFoundException) { return false; }
        catch (EntryPointNotFoundException) { return false; }
    }

    internal static DialogResult Show(string message, string title, MessageBoxButtons buttons, MessageBoxIcon icon)
    {
        return Show(null, message, title, buttons, icon);
    }

    internal static DialogResult Show(IWin32Window owner, string message, string title, MessageBoxButtons buttons,
        MessageBoxIcon icon, MessageBoxDefaultButton defaultButton = MessageBoxDefaultButton.Button1)
    {
        if (SystemInformation.HighContrast ||
            (buttons != MessageBoxButtons.OK && buttons != MessageBoxButtons.OKCancel && buttons != MessageBoxButtons.YesNo))
            return MessageBox.Show(owner, message, title, buttons, icon, defaultButton);

        message = message ?? String.Empty;
        string text = message.Replace("\r\n", "\n").Replace("\n", "\r\n");
        var screen = owner == null ? Screen.FromPoint(Cursor.Position) : Screen.FromHandle(owner.Handle);
        var ownerForm = owner as Form;
        var symbol = Symbol(icon);
        bool confirm = buttons != MessageBoxButtons.OK;
        bool noIsDefault = confirm && defaultButton == MessageBoxDefaultButton.Button2;

        using (var bodyFont = new Font("Verdana", 10))
        using (var buttonFont = new Font("Bahnschrift SemiBold Condensed", 13))
        using (var appIcon = ownerForm == null ? Icon.ExtractAssociatedIcon(Application.ExecutablePath) : null)
        using (var picture = symbol == null ? null : symbol.ToBitmap())
        using (var dialog = new Form {
            Text = title, BackColor = WindowColor, ForeColor = Color.White, Font = bodyFont,
            Icon = ownerForm == null ? appIcon : ownerForm.Icon, FormBorderStyle = FormBorderStyle.FixedDialog,
            MinimizeBox = false, MaximizeBox = false, ShowInTaskbar = owner == null,
            StartPosition = owner == null ? FormStartPosition.CenterScreen : FormStartPosition.CenterParent
        })
        {
            int width = Math.Min(540, Math.Max(280, screen.WorkingArea.Width - 48));
            int textWidth = width - 40 - (picture == null ? 0 : 44);
            int measured = TextRenderer.MeasureText(text, bodyFont, new Size(textWidth - 16, Int32.MaxValue),
                TextFormatFlags.WordBreak | TextFormatFlags.TextBoxControl | TextFormatFlags.NoPrefix).Height;
            int maxTextHeight = Math.Min(320, Math.Max(68, screen.WorkingArea.Height - 144));
            dialog.ClientSize = new Size(width, Math.Min(Math.Max(50, measured + 12), maxTextHeight) + 71);
            dialog.HandleCreated += (sender, args) => ApplyCaptionTheme(dialog.Handle);

            var layout = new TableLayoutPanel { ColumnCount = 1, RowCount = 2, Dock = DockStyle.Fill, Padding = new Padding(20, 18, 20, 15) };
            layout.RowStyles.Add(new RowStyle(SizeType.Percent, 100));
            layout.RowStyles.Add(new RowStyle(SizeType.AutoSize));
            var content = new TableLayoutPanel { ColumnCount = 2, Dock = DockStyle.Fill, Margin = Padding.Empty };
            content.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute, picture == null ? 0 : 44));
            content.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100));
            if (picture != null) {
                var glyph = new PictureBox { Image = picture, Size = new Size(32, 32), Margin = Padding.Empty, SizeMode = PictureBoxSizeMode.Zoom };
                content.Controls.Add(glyph, 0, 0);
            }
            var body = new TextBox {
                AccessibleName = "Dialog message", Text = text, Multiline = true, ReadOnly = true,
                BorderStyle = BorderStyle.None, BackColor = WindowColor, ForeColor = Color.White, TabStop = false,
                Dock = DockStyle.Fill, Margin = new Padding(0, 1, 0, 6),
                ScrollBars = measured + 12 > maxTextHeight ? ScrollBars.Vertical : ScrollBars.None
            };
            content.Controls.Add(body, 1, 0);
            layout.Controls.Add(content, 0, 0);

            var footer = new TableLayoutPanel { ColumnCount = 2, Dock = DockStyle.Top, AutoSize = true, Margin = Padding.Empty };
            footer.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100));
            footer.ColumnStyles.Add(new ColumnStyle(SizeType.AutoSize));
            var actions = new FlowLayoutPanel { Dock = DockStyle.Fill, AutoSize = true, WrapContents = false, Margin = Padding.Empty };
            var accept = ActionButton(buttons == MessageBoxButtons.YesNo ? "Yes" : "OK",
                buttons == MessageBoxButtons.YesNo ? DialogResult.Yes : DialogResult.OK, buttonFont, !noIsDefault);
            actions.Controls.Add(accept);
            Button cancel = accept;
            if (confirm) {
                cancel = ActionButton(buttons == MessageBoxButtons.YesNo ? "No" : "Cancel",
                    buttons == MessageBoxButtons.YesNo ? DialogResult.No : DialogResult.Cancel, buttonFont, noIsDefault);
                actions.Controls.Add(cancel);
            }
            if (icon == MessageBoxIcon.Error && message.Length > 0) {
                var copy = ActionButton("Copy details", DialogResult.None, buttonFont, false);
                copy.Anchor = AnchorStyles.Left;
                copy.Click += (sender, args) => {
                    try {
                        Clipboard.SetText(message);
                        copy.Text = "Copied";
                    } catch (ExternalException) {
                        body.Focus();
                        body.SelectAll();
                    }
                };
                footer.Controls.Add(copy, 0, 0);
            }
            footer.Controls.Add(actions, 1, 0);
            layout.Controls.Add(footer, 0, 1);
            dialog.Controls.Add(layout);
            dialog.AcceptButton = noIsDefault ? cancel : accept;
            dialog.CancelButton = cancel;
            dialog.Shown += (sender, args) => {
                body.SelectionStart = 0;
                (noIsDefault ? cancel : accept).Select();
            };
            return owner == null ? dialog.ShowDialog() : dialog.ShowDialog(owner);
        }
    }

    private static Icon Symbol(MessageBoxIcon icon)
    {
        switch (icon) {
            case MessageBoxIcon.Error: return SystemIcons.Error;
            case MessageBoxIcon.Warning: return SystemIcons.Warning;
            case MessageBoxIcon.Question: return SystemIcons.Question;
            case MessageBoxIcon.Information: return SystemIcons.Information;
            default: return null;
        }
    }

    private static Button ActionButton(string text, DialogResult result, Font font, bool primary)
    {
        var button = new Button {
            Text = text, DialogResult = result, Font = font, AutoSize = true, MinimumSize = new Size(78, 35),
            FlatStyle = FlatStyle.Flat, UseVisualStyleBackColor = false, Margin = new Padding(6, 0, 0, 0),
            Padding = new Padding(11, 0, 11, 0), BackColor = primary ? Accent : Field,
            ForeColor = primary ? AccentInk : Color.White
        };
        button.FlatAppearance.BorderSize = 0;
        button.FlatAppearance.MouseOverBackColor = primary ? Color.FromArgb(255, 164, 206) : Hover;
        return button;
    }
}
