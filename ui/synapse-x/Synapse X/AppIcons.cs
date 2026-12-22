using System.Drawing;

namespace Synapse_X
{
    /// <summary>
    /// One shared copy of the window icon. Each form's .resx used to embed its own
    /// 224 KB copy of the same .ico; the icon is embedded once and reused instead.
    /// </summary>
    internal static class AppIcons
    {
        private static Icon main;

        internal static Icon Main
        {
            get
            {
                if (main == null)
                {
                    using (var stream = typeof(AppIcons).Assembly
                        .GetManifestResourceStream("Synapse_X.Resources.syn2_JoE_icon.ico"))
                    {
                        main = new Icon(stream);
                    }
                }
                return main;
            }
        }
    }
}
