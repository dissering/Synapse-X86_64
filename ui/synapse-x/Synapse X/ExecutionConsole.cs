using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Imaging;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
using System.Windows.Forms;
using Timer = System.Windows.Forms.Timer;

namespace Synapse_X
{
    internal enum ConsoleEntryKind
    {
        Output,
        Warning,
        Error
    }

    internal sealed class ConsoleEntry
    {
        public DateTime TimestampUtc { get; set; } = DateTime.UtcNow;
        public ConsoleEntryKind Kind { get; set; }
        public int? Pid { get; set; }
        public string Source { get; set; } = "";
        public string Text { get; set; } = "";
        public ScriptErrorInfo ErrorReport { get; set; }
        public bool IsNotice { get; set; }

        internal static ConsoleEntry Output(int pid, string text)
        {
            return new ConsoleEntry
            {
                Kind = ConsoleEntryKind.Output,
                Pid = pid,
                Source = "Executor Output",
                Text = text ?? ""
            };
        }

        internal static ConsoleEntry Stream(int pid, byte level, string text)
        {
            return new ConsoleEntry
            {
                Kind = level == 1 ? ConsoleEntryKind.Warning
                    : level == 2 ? ConsoleEntryKind.Error
                    : ConsoleEntryKind.Output,
                Pid = pid,
                Source = "Executor Output",
                Text = text ?? ""
            };
        }

        internal static ConsoleEntry FromReport(ScriptErrorInfo report)
        {
            return new ConsoleEntry
            {
                Kind = ConsoleEntryKind.Error,
                Pid = report.Pid,
                Source = report.Source ?? "",
                Text = report.Message ?? "",
                TimestampUtc = report.TimestampUtc,
                ErrorReport = report
            };
        }

        internal static ConsoleEntry Notice(string text)
        {
            return new ConsoleEntry
            {
                Kind = ConsoleEntryKind.Warning,
                Source = "Console",
                Text = text ?? "",
                IsNotice = true
            };
        }

        internal string Format()
        {
            if (ErrorReport != null) return ErrorReport.FormatReport();
            string stamp = TimestampUtc.ToLocalTime().ToString("HH:mm:ss");
            var builder = new StringBuilder();
            builder.Append(stamp).Append(" -- ");
            builder.Append((Text ?? "").Replace("\r\n", "\n").Replace('\r', '\n').TrimEnd('\n'));
            return builder.ToString();
        }
    }

    internal static class ConsoleIcons
    {
        private const string InfoBase64 =
            "iVBORw0KGgoAAAANSUhEUgAAACAAAAAgCAYAAABzenr0AAAAAXNSR0IArs4c6QAAAARnQU1BAACxjwv8YQUAAAAJcEhZcwAADsMAAA7DAcdvqGQAAAHtSURBVFhH7dehbhRRFMbx72wgqahYgahAIJpQWVwFhD4AAoJBVCJpgkSSICoQCASCB6gEFCRAKCkJAsMDICpJSlJEE0Sb/4foDLlzmJ2d3e0GRH/JinNP7j1nZ++dmZXO/GORB7rYHtq+I+mypOXqsyDph6Tvkt5HxMuI2MtzZ2J7CXgMHLgH4IPt1bzOVIB7wK9cpA/gqe1zec3ebD/Mi04KeGt7Ma89VtX9qah+kv5XAtjIi8wKeJ7rtLI9BPbzAhmwbXsF2Mq5Duu53l+AZ3lWG2C5npNzowBfmtWS6pz3AmzppOG7OdcFWMt1/7B9M084bcCjsuagDGxfL+M5uVEGjQYkjd8kFdubkq7ZfpdzYyyVQW5gmOIuexHxKSI2c6JLRDQaaDyMgN2IuFqOdYmIUHUKcm4U28eDweB8HecrcJziefhWBrmBwxTPQ2cDr1I8D40GGnvA9qLt/YhYKMdHmWYPSLoSEV/roHEFIuJQ0ptyrEtxV7uVUq1s75TFWwFrwFG+g7WpnvUrtldzboR+9xngfp45K2A71+kEvMiLTAvYneiFRNWGBF7nxSZVFZ/8laxm+0HfPVECjoAnMxWv2V6vvkkvwOe+r+UT/TEBLkbEhu3bki7o5Ohesv1T0o6kjxEx/qid+Z/8BmYw+psyuNswAAAAAElFTkSuQmCC";
        private const string WarningBase64 =
            "iVBORw0KGgoAAAANSUhEUgAAACAAAAAgCAYAAABzenr0AAAAAXNSR0IArs4c6QAAAARnQU1BAACxjwv8YQUAAAAJcEhZcwAADsMAAA7DAcdvqGQAAAGrSURBVFhH7dahTgNBEMbx2wZRgUSUpIIHQCBqSDA4BAJRgUDwAEhEJQkCwQNUIBAI4BkQiEpEBQIBDgEOEkRFk/+H4Lb0Pq6lV3qiCT/VzM3OzGV3m0uSf/NKUgvoAvfAqaQFzykNcCIDXHpeKYBVoO8D6GuILc+fOeDGG0fAQ6lbATS9qQMOfd1MSKoCj97QAW+Slnz9n0lqebNRgLav/xNJtfTNJgL0gVWvMzXg3Jv8Brj1OlMBGl48Ag4k7Xg8ApperzCg44WjmOPxKD201WzFAoBdLzos5nnctLJVJ5Reu2evNmwodyTgQ1ItW/1bxQNDWiGEugeLCiEsSjrx+FhAHej527iY7/E8QCPbZQzgwgvkAbYlrXk8D9DxPrkkbfjiWQH2vN8PwJ0vnJX0UGeuZeYQStoPIUy0V5LekyTZlLQu6cmf50kPdf61lLQIvPjUowDncW3eF9IoQA/4ebskHXnyOOmwK5JW0g+RiQFnsW+IP4BuCGFtMFGJJL1WKpXlxM7A9P/ZxQ16DQYIIVwPHpfvygNJ8rUNx0UOYlHAG9Au9cP139z5BLuuEWYYUQxRAAAAAElFTkSuQmCC";
        private const string ErrorBase64 =
            "iVBORw0KGgoAAAANSUhEUgAAACAAAAAgCAYAAABzenr0AAAAAXNSR0IArs4c6QAAAARnQU1BAACxjwv8YQUAAAAJcEhZcwAADsMAAA7DAcdvqGQAAAINSURBVFhH7ZehbxRBFMbfIwjEiROIigrEJZysqKhAlARDgiChAlGJrEBWklQiKhAI/gAkJBUVhLQEEgSiOBAkIEhoAklJ2gRR8vsQnV1mX7e3u3ebgOgvWTE7+73v7cybnVmzc/4xHm9MQtJQ0l0zu2pmo3RdMrMfZrZvZi/d/bm7f4namZA0BzwEDtQCYEfSQowzFcAa8CuatAF4JOlijNkaSQ9i0K4ALyQNYuxGUva9kKak/UgAqzHIrABPok8tkobA9xigJ5aj3ymAx1HVF8C76FchrfMzAdYk3QC+1fQdAiuSbse+HGAp+pY0iYshlDTOkwAOJV2zkxEcVSVVgI3oWwJsRkFOMh1blkRunj5YH6IuB9iLviXAXhREYhJdzJX00bcE+BwFdeRJWAfzgtzzQt4ws6+hfRYDM7uctYfpakTS77wdE6h01iHpyN1vuvsbSXOSxu7+0d2vS9qPz9fwKd4oAbbicOXUFVysibolmgNsRd8S4F4U5AArVjPneRLAYlVVBdiMviWSBpO2XuAWMKoruLQkFyUtxL7A5HMC8Cwq+gLYiX6nAJaA4yjuiebNyE6SuB+VswI8jT4T6XMqgNedDiT2tyC3Y7CuJPPuR7ICSevT1ARwnDa36c0LJC2nN2kF8LZxuSU6/ZgA8+6+KulOsRe4+xVJP81s18xeufuuu7+P2nP+W/4A27Zs1OrLfywAAAAASUVORK5CYII=";

        private static readonly Lazy<Bitmap> Info = new Lazy<Bitmap>(() => Load(InfoBase64));
        private static readonly Lazy<Bitmap> Warning = new Lazy<Bitmap>(() => Load(WarningBase64));
        private static readonly Lazy<Bitmap> Error = new Lazy<Bitmap>(() => Load(ErrorBase64));

        private static Bitmap Load(string base64)
        {
            byte[] bytes = Convert.FromBase64String(base64);
            using (var stream = new MemoryStream(bytes))
            using (var source = new Bitmap(stream))
                return new Bitmap(source);
        }

        internal static Color ColorFor(ConsoleEntryKind kind)
        {
            switch (kind)
            {
                case ConsoleEntryKind.Warning: return Color.FromArgb(245, 199, 107);
                case ConsoleEntryKind.Error: return Color.FromArgb(255, 107, 107);
                default: return Color.FromArgb(235, 235, 235);
            }
        }

        internal static void Draw(Graphics graphics, ConsoleEntryKind kind, Rectangle bounds)
        {
            Bitmap bitmap = kind == ConsoleEntryKind.Warning ? Warning.Value
                : kind == ConsoleEntryKind.Error ? Error.Value : Info.Value;
            Color color = ColorFor(kind);
            var matrix = new ColorMatrix(new[]
            {
                new[] { color.R / 255f, 0f, 0f, 0f, 0f },
                new[] { 0f, color.G / 255f, 0f, 0f, 0f },
                new[] { 0f, 0f, color.B / 255f, 0f, 0f },
                new[] { 0f, 0f, 0f, 1f, 0f },
                new[] { 0f, 0f, 0f, 0f, 1f }
            });
            using (var attributes = new ImageAttributes())
            {
                attributes.SetColorMatrix(matrix, ColorMatrixFlag.Default, ColorAdjustType.Bitmap);
                graphics.DrawImage(bitmap, bounds, 0, 0, bitmap.Width, bitmap.Height, GraphicsUnit.Pixel, attributes);
            }
        }
    }

    internal sealed class ConsoleLogCanvas : Control
    {
        private const int IconSize = 15;
        private const int LeftPad = 12;
        private const int TextLeft = LeftPad + IconSize + 9;
        private const int TopPad = 10;
        private const int RightPad = 10;
        private const int TabWidth = 4;
        private const int MaxLogCharacters = 400000;

        private sealed class LogLine
        {
            public ConsoleEntryKind Kind;
            public string Timestamp = "";
            public string Text = "";
            public bool Icon;
            public bool Trace;
            public int Indent;
            public int BlockId;
            public int RepeatCount = 1;
            public bool Notice;
        }

        private sealed class Row
        {
            public LogLine Line;
            public string Text;
            public bool First;
            public int Indent;
        }

        private readonly List<LogLine> lines = new List<LogLine>();
        private readonly List<Row> rows = new List<Row>();
        private readonly Font logFont = new Font("Consolas", 9F, FontStyle.Regular, GraphicsUnit.Point);
        private readonly Font boldFont = new Font("Consolas", 9F, FontStyle.Bold, GraphicsUnit.Point);
        private int characterWidth = 7;
        private int lineHeight = 16;
        private int totalCharacters;
        private int firstVisibleRow;
        private bool layoutDirty = true;
        private int lastLayoutWidth = -1;
        private int nextBlockId = 1;
        private int droppedBlockCount;
        private string lastEntrySignature;
        private LogLine lastEntryFirstLine;

        internal event Action ScrollMetricsChanged;

        internal ConsoleLogCanvas()
        {
            Name = "LogOutput";
            BackColor = Color.FromArgb(30, 30, 30);
            ForeColor = Color.FromArgb(230, 230, 230);
            TabStop = false;
            SetStyle(ControlStyles.OptimizedDoubleBuffer | ControlStyles.AllPaintingInWmPaint
                | ControlStyles.UserPaint | ControlStyles.ResizeRedraw, true);
        }

        internal int ScrollMaximum
        {
            get
            {
                EnsureLayout();
                int visible = VisibleRows;
                return Math.Max(0, rows.Count - visible);
            }
        }

        internal int ScrollLargeChange
        {
            get
            {
                EnsureLayout();
                return Math.Max(1, VisibleRows);
            }
        }

        internal int ScrollValue
        {
            get { EnsureLayout(); return firstVisibleRow; }
            set
            {
                EnsureLayout();
                int clamped = Math.Max(0, Math.Min(value, ScrollMaximum));
                if (clamped == firstVisibleRow) return;
                firstVisibleRow = clamped;
                Invalidate();
            }
        }

        private int VisibleRows
        {
            get { return Math.Max(1, (Math.Max(1, Height - TopPad * 2)) / lineHeight); }
        }

        internal void AppendEntry(ConsoleEntry entry)
        {
            if (entry == null || IsDisposed) return;
            string signature = EntrySignature(entry);
            if (signature != null && signature == lastEntrySignature && lastEntryFirstLine != null)
            {
                // Same entry again: fold it into the previous row instead of stacking copies.
                lastEntryFirstLine.RepeatCount++;
                layoutDirty = true;
                RebuildLayout();
                ScrollToBottom();
                return;
            }
            var added = new List<LogLine>();
            int blockId = nextBlockId;
            string stamp = entry.TimestampUtc.ToLocalTime().ToString("HH:mm:ss");
            string body = (entry.Text ?? "").Replace("\r\n", "\n").Replace('\r', '\n').TrimEnd('\n');
            if (entry.ErrorReport != null)
            {
                var report = entry.ErrorReport;
                string message = (report.Message ?? "").Replace("\r\n", "\n").Replace('\r', '\n').TrimEnd('\n');
                string[] messageLines = message.Split('\n');
                string first = ScriptErrorInfo.KindLabel(report.Kind);
                if (!string.IsNullOrWhiteSpace(report.Source))
                    first += " (" + report.Source.Trim() + ")";
                if (messageLines.Length > 0 && messageLines[0].Length > 0)
                    first += ": " + messageLines[0];
                added.Add(new LogLine { Kind = ConsoleEntryKind.Error, Timestamp = stamp, Text = first, Icon = true, BlockId = blockId });
                for (int index = 1; index < messageLines.Length; index++)
                    added.Add(new LogLine { Kind = ConsoleEntryKind.Error, Text = messageLines[index], Indent = 3, BlockId = blockId });
                if (!string.IsNullOrWhiteSpace(report.Traceback) &&
                    !string.Equals(report.Traceback.Trim(), message.Trim(), StringComparison.Ordinal))
                {
                    foreach (string traceLine in report.Traceback.Replace("\r\n", "\n").Replace('\r', '\n').Split('\n'))
                    {
                        if (traceLine.Length == 0) continue;
                        added.Add(new LogLine
                        {
                            Kind = ConsoleEntryKind.Error,
                            Text = traceLine,
                            Trace = true,
                            Indent = 5,
                            BlockId = blockId
                        });
                    }
                }
            }
            else
            {
                string[] bodyLines = body.Split('\n');
                if (bodyLines.Length == 0) bodyLines = new[] { "" };
                for (int index = 0; index < bodyLines.Length; index++)
                {
                    string text = bodyLines[index].Replace("\t", new string(' ', TabWidth));
                    added.Add(new LogLine
                    {
                        Kind = entry.Kind,
                        Timestamp = index == 0 ? stamp : "",
                        Text = text,
                        Icon = index == 0,
                        Indent = index == 0 ? 0 : 3,
                        BlockId = blockId
                    });
                }
            }
            if (added.Count == 0) return;
            nextBlockId++;
            lastEntrySignature = signature;
            lastEntryFirstLine = added[0];
            foreach (var line in added)
            {
                lines.Add(line);
                totalCharacters += LineCost(line);
            }
            TrimToLimit();
            layoutDirty = true;
            RebuildLayout();
            ScrollToBottom();
        }

        private static int LineCost(LogLine line)
        {
            return (line.Timestamp?.Length ?? 0) + (line.Text?.Length ?? 0) + 8;
        }

        private void TrimToLimit()
        {
            var removedBlocks = new HashSet<int>();
            bool noticeRemoved = false;
            while (totalCharacters > MaxLogCharacters && lines.Count > 1)
            {
                var line = lines[0];
                totalCharacters -= LineCost(line);
                lines.RemoveAt(0);
                if (line.Notice)
                {
                    noticeRemoved = true;
                    continue;
                }
                removedBlocks.Add(line.BlockId);
                if (ReferenceEquals(line, lastEntryFirstLine))
                {
                    // The row a repeat would fold into is gone; start a fresh block.
                    lastEntrySignature = null;
                    lastEntryFirstLine = null;
                }
            }
            if (removedBlocks.Count == 0 && !noticeRemoved) return;
            droppedBlockCount += removedBlocks.Count;
            string text = droppedBlockCount == 1
                ? "1 entry dropped (console limit)"
                : droppedBlockCount + " entries dropped (console limit)";
            if (lines.Count > 0 && lines[0].Notice)
            {
                totalCharacters -= LineCost(lines[0]);
                lines[0].Text = text;
                totalCharacters += LineCost(lines[0]);
            }
            else
            {
                var notice = new LogLine
                {
                    Kind = ConsoleEntryKind.Warning,
                    Text = text,
                    Notice = true,
                    BlockId = 0
                };
                lines.Insert(0, notice);
                totalCharacters += LineCost(notice);
            }
        }

        private static string NormalizeLogText(string text)
        {
            return (text ?? "").Replace("\r\n", "\n").Replace('\r', '\n').TrimEnd('\n');
        }

        private static string EntrySignature(ConsoleEntry entry)
        {
            if (entry.IsNotice) return null;
            string text = entry.ErrorReport != null
                ? NormalizeLogText(entry.ErrorReport.Message) + "\0" + NormalizeLogText(entry.ErrorReport.Traceback)
                : NormalizeLogText(entry.Text);
            return ((int)entry.Kind).ToString() + "\0" + (entry.Source ?? "") + "\0" + text;
        }

        internal void ClearLog()
        {
            lines.Clear();
            rows.Clear();
            totalCharacters = 0;
            firstVisibleRow = 0;
            nextBlockId = 1;
            droppedBlockCount = 0;
            lastEntrySignature = null;
            lastEntryFirstLine = null;
            layoutDirty = true;
            ScrollMetricsChanged?.Invoke();
            Invalidate();
        }

        internal string CopyAllText()
        {
            var builder = new StringBuilder();
            foreach (var line in lines)
            {
                if (!string.IsNullOrEmpty(line.Timestamp))
                    builder.Append(line.Timestamp).Append(" -- ");
                if (line.Trace) builder.Append("    ");
                builder.Append(line.Text ?? "");
                if (line.RepeatCount > 1) builder.Append(" (x").Append(line.RepeatCount).Append(')');
                builder.AppendLine();
            }
            return builder.ToString();
        }

        private void ScrollToBottom()
        {
            EnsureLayout();
            firstVisibleRow = ScrollMaximum;
            ScrollMetricsChanged?.Invoke();
            Invalidate();
        }

        private void EnsureLayout()
        {
            int width = Math.Max(1, ClientSize.Width);
            if (layoutDirty || width != lastLayoutWidth)
                RebuildLayout();
        }

        private void RebuildLayout()
        {
            layoutDirty = false;
            lastLayoutWidth = Math.Max(1, ClientSize.Width);
            rows.Clear();
            using (var graphics = CreateGraphics())
            {
                characterWidth = Math.Max(4, TextRenderer.MeasureText(graphics, "0000000000", logFont,
                    Size.Empty, TextFormatFlags.NoPadding).Width / 10);
                lineHeight = Math.Max(14, logFont.Height + 2);
            }
            int baseChars = Math.Max(8, (lastLayoutWidth - TextLeft - RightPad) / characterWidth);
            for (int lineIndex = 0; lineIndex < lines.Count; lineIndex++)
            {
                var line = lines[lineIndex];
                int prefixWidth = string.IsNullOrEmpty(line.Timestamp)
                    ? 0 : (line.Timestamp.Length + 4) * characterWidth;
                int firstChars = Math.Max(4, (lastLayoutWidth - TextLeft - RightPad - prefixWidth - line.Indent * characterWidth) / characterWidth);
                string text = line.Text ?? "";
                if (line.RepeatCount > 1) text += " (x" + line.RepeatCount + ")";
                int position = 0;
                bool first = true;
                do
                {
                    int available = first ? firstChars : baseChars;
                    if (available < 4) available = 4;
                    int count = Math.Min(available, text.Length - position);
                    string segment = text.Substring(position, count);
                    rows.Add(new Row
                    {
                        Line = line,
                        Text = segment,
                        First = first,
                        Indent = first ? line.Indent : 3
                    });
                    position += count;
                    first = false;
                } while (position < text.Length);
            }
            int visible = VisibleRows;
            firstVisibleRow = Math.Max(0, Math.Min(firstVisibleRow, Math.Max(0, rows.Count - visible)));
            ScrollMetricsChanged?.Invoke();
        }

        protected override void OnResize(EventArgs e)
        {
            base.OnResize(e);
            layoutDirty = true;
            RebuildLayout();
            Invalidate();
        }

        protected override void OnMouseWheel(MouseEventArgs e)
        {
            base.OnMouseWheel(e);
            int delta = Math.Sign(e.Delta) * Math.Max(1, 3);
            ScrollValue = firstVisibleRow - delta;
        }

        protected override void OnPaint(PaintEventArgs e)
        {
            EnsureLayout();
            var graphics = e.Graphics;
            graphics.Clear(BackColor);
            graphics.TextRenderingHint = System.Drawing.Text.TextRenderingHint.ClearTypeGridFit;
            int visible = VisibleRows + 1;
            int end = Math.Min(rows.Count, firstVisibleRow + visible);
            for (int index = firstVisibleRow; index < end; index++)
            {
                var row = rows[index];
                int y = TopPad + (index - firstVisibleRow) * lineHeight;
                var line = row.Line;
                if (row.First && line.Icon)
                {
                    var iconBounds = new Rectangle(LeftPad, y + Math.Max(0, (lineHeight - IconSize) / 2), IconSize, IconSize);
                    ConsoleIcons.Draw(graphics, line.Kind, iconBounds);
                }
                int x = TextLeft + row.Indent * characterWidth;
                Color textColor = line.Trace ? Color.FromArgb(212, 122, 122) : ConsoleIcons.ColorFor(line.Kind);
                if (line.Kind == ConsoleEntryKind.Output && !line.Trace && line.Text.Length == 0)
                    textColor = Color.FromArgb(230, 230, 230);
                if (row.First && !string.IsNullOrEmpty(line.Timestamp))
                {
                    string prefix = line.Timestamp + " -- ";
                    TextRenderer.DrawText(graphics, prefix, logFont, new Point(x, y),
                        Color.FromArgb(146, 146, 146), TextFormatFlags.NoPadding);
                    x += TextRenderer.MeasureText(graphics, prefix, logFont, Size.Empty, TextFormatFlags.NoPadding).Width;
                }
                Font font = line.Icon && line.Kind != ConsoleEntryKind.Output ? boldFont : logFont;
                TextRenderer.DrawText(graphics, row.Text, font, new Point(x, y), textColor, TextFormatFlags.NoPadding);
            }
        }

        protected override void Dispose(bool disposing)
        {
            if (disposing)
            {
                logFont.Dispose();
                boldFont.Dispose();
            }
            base.Dispose(disposing);
        }
    }

    internal sealed class ExecutionConsoleForm : Form
    {
        private const int MaxDisplayedCharacters = 400000;
        private const int BorderWidth = 6;

        private const int HTLEFT = 10;
        private const int HTRIGHT = 11;
        private const int HTTOP = 12;
        private const int HTTOPLEFT = 13;
        private const int HTTOPRIGHT = 14;
        private const int HTBOTTOM = 15;
        private const int HTBOTTOMLEFT = 16;
        private const int HTBOTTOMRIGHT = 17;

        private static readonly Color ShellColor = Color.FromArgb(51, 51, 51);
        private static readonly Color TopBarColor = Color.FromArgb(61, 61, 61);
        private static readonly Color PanelColor = Color.FromArgb(30, 30, 30);
        private static readonly Color LogTextColor = Color.FromArgb(230, 230, 230);
        private static readonly Color ButtonHoverColor = Color.FromArgb(44, 61, 80);
        private static readonly Color ButtonClickColor = Color.FromArgb(54, 72, 88);

        private readonly ConsoleLogCanvas logOutput;
        private readonly VScrollBar logScroll;
        private bool topBarMouseDown;
        private Point dragOffset;
        private Timer fadeInTimer;
        private bool updatingLogScroll;

        internal ExecutionConsoleForm()
        {
            Name = "Console";
            Text = GenerateRandomString(12);
            FormBorderStyle = FormBorderStyle.None;
            StartPosition = FormStartPosition.CenterParent;
            ClientSize = new Size(820, 460);
            MinimumSize = new Size(560, 320);
            BackColor = ShellColor;
            ForeColor = Color.White;
            Font = new Font("Segoe UI", 9F);
            ShowInTaskbar = true;
            AutoScaleDimensions = new SizeF(7F, 15F);
            AutoScaleMode = AutoScaleMode.Font;
            try
            {
                var icon = System.Drawing.Icon.ExtractAssociatedIcon(Application.ExecutablePath);
                if (icon != null) this.Icon = icon;
            }
            catch (Exception ex)
            {
                Trace.TraceWarning("Console icon could not be loaded: {0}", ex.Message);
            }

            var topBar = new Panel
            {
                Name = "TopBar",
                Dock = DockStyle.Top,
                Size = new Size(ClientSize.Width, 31),
                BackColor = TopBarColor
            };

            var logo = new PictureBox
            {
                Name = "Logo",
                Location = new Point(4, 4),
                Size = new Size(23, 23),
                BackColor = Color.Transparent,
                BackgroundImage = global::Synapse_X.Properties.Resources.syn2_JoE_icon,
                BackgroundImageLayout = ImageLayout.Stretch,
                TabStop = false
            };

            var titleLabel = new Label
            {
                Name = "synlabel",
                Text = $"{GlobalVariables.ExploitName} - Console",
                Anchor = AnchorStyles.Top | AnchorStyles.Left | AnchorStyles.Right,
                Location = new Point(33, 0),
                Size = new Size(ClientSize.Width - 66, 31),
                BackColor = Color.Transparent,
                Font = new Font("Segoe UI Semibold", 9.5F, FontStyle.Bold, GraphicsUnit.Point),
                ForeColor = Color.White,
                TextAlign = ContentAlignment.MiddleCenter
            };

            var minimizeButton = CreateCaptionButton("_", new Point(ClientSize.Width - 20, 0));
            minimizeButton.Name = "Minimize";
            minimizeButton.Anchor = AnchorStyles.Top | AnchorStyles.Right;
            minimizeButton.Click += (_, _) => WindowState = FormWindowState.Minimized;

            topBar.MouseDown += TopBar_MouseDown;
            topBar.MouseMove += TopBar_MouseMove;
            topBar.MouseUp += TopBar_MouseUp;
            titleLabel.MouseDown += TopBar_MouseDown;
            titleLabel.MouseMove += TopBar_MouseMove;
            titleLabel.MouseUp += TopBar_MouseUp;

            topBar.Controls.Add(minimizeButton);
            topBar.Controls.Add(titleLabel);
            topBar.Controls.Add(logo);

            var mainPanel = new Panel
            {
                Name = "mainPanel",
                Location = new Point(12, 37),
                Size = new Size(ClientSize.Width - 24, ClientSize.Height - 49),
                BackColor = PanelColor,
                Anchor = AnchorStyles.Top | AnchorStyles.Bottom | AnchorStyles.Left | AnchorStyles.Right
            };

            var logContainer = new Panel
            {
                Name = "LogContainer",
                Location = new Point(12, 12),
                Size = new Size(mainPanel.Width - 24, mainPanel.Height - 69),
                BackColor = PanelColor,
                Anchor = AnchorStyles.Top | AnchorStyles.Bottom | AnchorStyles.Left | AnchorStyles.Right
            };

            logOutput = new ConsoleLogCanvas
            {
                Dock = DockStyle.Fill
            };
            logScroll = new VScrollBar
            {
                Name = "LogScroll",
                Dock = DockStyle.Right,
                Width = 16,
                BackColor = PanelColor,
                TabStop = false
            };
            logScroll.ValueChanged += (_, _) =>
            {
                if (updatingLogScroll) return;
                logOutput.ScrollValue = logScroll.Value;
            };
            logOutput.ScrollMetricsChanged += () =>
            {
                if (logScroll.IsDisposed || updatingLogScroll) return;
                updatingLogScroll = true;
                try
                {
                    int maximum = logOutput.ScrollMaximum;
                    int largeChange = logOutput.ScrollLargeChange;
                    logScroll.Maximum = maximum + largeChange - 1;
                    logScroll.LargeChange = largeChange;
                    logScroll.SmallChange = 1;
                    logScroll.Enabled = maximum > 0;
                    int value = Math.Max(0, Math.Min(logOutput.ScrollValue, maximum));
                    if (logScroll.Value != value) logScroll.Value = value;
                }
                finally { updatingLogScroll = false; }
            };
            logContainer.Controls.Add(logOutput);
            logContainer.Controls.Add(logScroll);

            var copyButton = CreateContentButton("Copy All", new Point(12, mainPanel.Height - 47));
            copyButton.Name = "CopyAll";
            copyButton.Anchor = AnchorStyles.Bottom | AnchorStyles.Left;
            copyButton.Click += (_, _) => CopyText();

            var clearButton = CreateContentButton("Clear", new Point(118, mainPanel.Height - 47));
            clearButton.Name = "Clear";
            clearButton.Anchor = AnchorStyles.Bottom | AnchorStyles.Left;
            clearButton.Click += (_, _) => logOutput.ClearLog();

            mainPanel.Controls.Add(logContainer);
            mainPanel.Controls.Add(copyButton);
            mainPanel.Controls.Add(clearButton);

            Controls.Add(mainPanel);
            Controls.Add(topBar);

            Opacity = 0;
            fadeInTimer = new Timer { Interval = 5 };
            fadeInTimer.Tick += FadeInTimer_Tick;
            fadeInTimer.Start();
        }

        protected override bool ShowWithoutActivation => true;

        private Button CreateCaptionButton(string text, Point location)
        {
            var button = new Button
            {
                Text = text,
                Location = location,
                Size = new Size(20, 23),
                BackColor = Color.Transparent,
                ForeColor = Color.White,
                FlatStyle = FlatStyle.Flat,
                UseVisualStyleBackColor = false,
                Font = new Font("Segoe UI", 8.25F, FontStyle.Regular, GraphicsUnit.Point)
            };
            button.FlatAppearance.BorderSize = 0;
            button.FlatAppearance.MouseOverBackColor = ButtonHoverColor;
            button.FlatAppearance.MouseDownBackColor = ButtonClickColor;
            button.MouseEnter += FlatButton_MouseEnter;
            button.MouseLeave += FlatButton_MouseLeave;
            return button;
        }

        private Button CreateContentButton(string text, Point location)
        {
            var button = new Button
            {
                Text = text,
                Location = location,
                Size = new Size(100, 35),
                BackColor = TopBarColor,
                ForeColor = Color.White,
                FlatStyle = FlatStyle.Flat,
                UseVisualStyleBackColor = false,
                Font = new Font("Segoe UI", 11F, FontStyle.Regular, GraphicsUnit.Point)
            };
            button.FlatAppearance.BorderSize = 0;
            button.FlatAppearance.MouseOverBackColor = ButtonHoverColor;
            button.FlatAppearance.MouseDownBackColor = ButtonClickColor;
            button.MouseEnter += FlatButton_MouseEnter;
            button.MouseLeave += FlatButton_MouseLeave;
            return button;
        }

        private void FadeInTimer_Tick(object sender, EventArgs e)
        {
            if (Opacity < 1)
            {
                Opacity += 0.05;
            }
            else
            {
                fadeInTimer?.Stop();
            }
        }

        private void TopBar_MouseDown(object sender, MouseEventArgs e)
        {
            if (e.Button == MouseButtons.Left)
            {
                topBarMouseDown = true;
                dragOffset = new Point(e.X, e.Y);
            }
        }

        private void TopBar_MouseUp(object sender, MouseEventArgs e)
        {
            topBarMouseDown = false;
        }

        private void TopBar_MouseMove(object sender, MouseEventArgs e)
        {
            if (topBarMouseDown)
            {
                Point newLocation = new Point(e.X - dragOffset.X, e.Y - dragOffset.Y);
                Location = new Point(Left + newLocation.X, Top + newLocation.Y);
            }
        }

        private void FlatButton_MouseEnter(object sender, EventArgs e)
        {
            if (sender is Button button)
            {
                button.FlatAppearance.BorderSize = 1;
                button.FlatAppearance.BorderColor = Color.Gray;
            }
        }

        private void FlatButton_MouseLeave(object sender, EventArgs e)
        {
            if (sender is Button button)
            {
                button.FlatAppearance.BorderSize = 0;
            }
        }

        private static string GenerateRandomString(int length)
        {
            const string chars = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
            Random random = new Random();
            return new string(Enumerable.Repeat(chars, length)
                .Select(s => s[random.Next(s.Length)]).ToArray());
        }

        protected override void OnFormClosing(FormClosingEventArgs e)
        {
            if (e.CloseReason == CloseReason.UserClosing)
            {
                e.Cancel = true;
                return;
            }
            base.OnFormClosing(e);
        }

        protected override void OnFormClosed(FormClosedEventArgs e)
        {
            fadeInTimer?.Stop();
            fadeInTimer?.Dispose();
            fadeInTimer = null;
            base.OnFormClosed(e);
        }

        protected override void Dispose(bool disposing)
        {
            if (disposing)
            {
                fadeInTimer?.Stop();
                fadeInTimer?.Dispose();
                fadeInTimer = null;
            }
            base.Dispose(disposing);
        }

        protected override void WndProc(ref Message m)
        {
            const int WM_NCHITTEST = 0x84;
            const int HTCLIENT = 1;

            if (m.Msg == WM_NCHITTEST)
            {
                base.WndProc(ref m);
                if (WindowState == FormWindowState.Maximized) return;
                if ((int)m.Result == HTCLIENT)
                {
                    Point screenPoint = new Point(m.LParam.ToInt32());
                    Point clientPoint = PointToClient(screenPoint);
                    if (clientPoint.Y <= BorderWidth)
                    {
                        if (clientPoint.X <= BorderWidth)
                            m.Result = (IntPtr)HTTOPLEFT;
                        else if (clientPoint.X < (Size.Width - BorderWidth))
                            m.Result = (IntPtr)HTTOP;
                        else
                            m.Result = (IntPtr)HTTOPRIGHT;
                    }
                    else if (clientPoint.Y <= (Size.Height - BorderWidth))
                    {
                        if (clientPoint.X <= BorderWidth)
                            m.Result = (IntPtr)HTLEFT;
                        else if (clientPoint.X > (Size.Width - BorderWidth))
                            m.Result = (IntPtr)HTRIGHT;
                    }
                    else
                    {
                        if (clientPoint.X <= BorderWidth)
                            m.Result = (IntPtr)HTBOTTOMLEFT;
                        else if (clientPoint.X < (Size.Width - BorderWidth))
                            m.Result = (IntPtr)HTBOTTOM;
                        else
                            m.Result = (IntPtr)HTBOTTOMRIGHT;
                    }
                }
                return;
            }
            base.WndProc(ref m);
        }

        internal bool AppendEntry(ConsoleEntry entry)
        {
            if (entry == null || IsDisposed) return false;
            if (InvokeRequired)
            {
                try
                {
                    BeginInvoke(new Action(() => AppendEntry(entry)));
                    return true;
                }
                catch (ObjectDisposedException) { return false; }
                catch (InvalidOperationException) { return false; }
            }
            logOutput.AppendEntry(entry);
            return true;
        }

        internal void ClearLog()
        {
            if (IsDisposed) return;
            if (InvokeRequired)
            {
                try { BeginInvoke(new Action(ClearLog)); }
                catch (ObjectDisposedException) { }
                catch (InvalidOperationException) { }
                return;
            }
            logOutput.ClearLog();
        }

        private void CopyText()
        {
            string text = logOutput?.CopyAllText();
            if (string.IsNullOrEmpty(text)) return;
            try { Clipboard.SetText(text); }
            catch (ExternalException ex)
            {
                Trace.TraceWarning("Console log could not be copied: {0}", ex.Message);
            }
            catch (ThreadStateException ex)
            {
                Trace.TraceWarning("Console log could not be copied: {0}", ex.Message);
            }
        }
    }
}
