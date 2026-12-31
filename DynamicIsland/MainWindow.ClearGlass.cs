using System;
using System.Diagnostics;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Media;
using DynamicIsland.Interop;
using DynamicIsland.Services;

namespace DynamicIsland
{
    public partial class MainWindow
    {
        // ------------------------------------------------------------------ the Glass look over the desktop: clear glass

        // Windows' own blur is so strong that nothing behind it can be made out, and it cannot be turned down. Over the desktop the
        // island knows what is behind it, your desktop picture, so it blurs that itself, only a little. Over a window it stays with
        // Windows' blur, which follows whatever moves there and keeps words easy to read on a page of text. A moving wallpaper is not a
        // picture the island can read: there Windows' blur is let through only in part, so the wallpaper itself shows and keeps moving.

        const int ClearHeight = 520;
        Brush _clearGlass;
        bool _glassOverApp = true, _wallMoves;
        static readonly Brush GlassLight = Frozen(new LinearGradientBrush(Color.FromArgb(0x70, 0x0C, 0x0E, 0x14), Color.FromArgb(0x80, 0x08, 0x09, 0x0D), 90));
        DateTime _wallAsked;
        (double x, double y, double s) _clearFor;
        int _clearTurn;

        Brush GlassFill => _glassOverApp ? GlassTint : _wallMoves ? GlassLight : _clearGlass ?? GlassTint;

        void LayGlass()
        {
            if (!LiveGlass) return;
            _pane.Clear(!_glassOverApp && _wallMoves);
            IslandShape.Fill = GlassFill;
        }

        /// <summary>A few times a second while the look is on: is a window behind the island, or the desktop?</summary>
        void TickGlass()
        {
            if (!LiveGlass || !GlassVisible) return;
            // the wallpaper program may start after the island, or be closed
            if (_clearFor != (Left, Top, Dpi) || DateTime.Now - _wallAsked > TimeSpan.FromSeconds(30)) MakeClearGlass();
            var r = IslandRectPx();
            int low = r.Y + r.Height - 3, mid = r.Y + r.Height / 2;
            bool over = _clearGlass == null && !_wallMoves || Behind(r.X + 6, mid) || Behind(r.X + r.Width / 2, mid) || Behind(r.X + r.Width - 6, mid)
                     || Behind(r.X + 20, low) || Behind(r.X + r.Width - 20, low);
            if (over == _glassOverApp) return;
            _glassOverApp = over;
            LayGlass();
        }

        bool Behind(int x, int y) => Native.IsAppWindowBelow(_hwnd, x, y);

        /// <summary>A moving wallpaper is not the picture Windows knows about.</summary>
        static bool MovingWallpaper()
        {
            if (!string.IsNullOrEmpty(Environment.GetEnvironmentVariable("DI_TEST_WALLPAPER"))) return false;
            foreach (var name in new[] { "wallpaper32", "wallpaper64", "Lively" })
            {
                var found = Process.GetProcessesByName(name);
                foreach (var p in found) p.Dispose();
                if (found.Length > 0) return true;
            }
            return false;
        }

        async void MakeClearGlass()
        {
            var place = (Left, Top, Dpi);
            bool same = _clearFor == place && (_clearGlass != null || _wallMoves), moves = false;
            _clearFor = place;
            _wallAsked = DateTime.Now;
            int turn = ++_clearTurn;
            Brush made = null;
            try
            {
                moves = await Task.Run(MovingWallpaper);
                if (turn != _clearTurn || same && moves == _wallMoves) return;
                var scene = moves ? null : Scene();
                var pic = moves ? null : await Task.Run(() => Glass.Clear((int)WinW, ClearHeight, scene));
                // laid down in the window's own points: the island opens and closes over it, and the picture stays where it is
                if (pic != null) made = Frozen(new ImageBrush(pic) { ViewportUnits = BrushMappingMode.Absolute, Viewport = new Rect(0, 0, WinW, ClearHeight), Stretch = Stretch.Fill, TileMode = TileMode.None });
            }
            catch (Exception e) { App.Trace("Clear glass: " + e.Message); }
            if (turn != _clearTurn) return; // the desktop picture changed again meanwhile
            _clearGlass = made;
            _wallMoves = moves;
            LayGlass();
        }
    }
}
