using System.Windows;
using System.Windows.Controls;
using NbaWidget.Core;

namespace NbaWidget.App;

/// <summary>Every change applies immediately, so there is no save button.</summary>
public partial class SettingsWindow : Window
{
    public SettingsWindow(Settings settings, Action<Func<Settings, Settings>> change)
    {
        InitializeComponent();
        foreach (var team in NbaTeams.All)
        {
            var box = new CheckBox { Content = team.Name, IsChecked = settings.FavoriteTeams.Contains(team.Abbreviation), FontSize = 12 };
            box.Click += (_, _) => change(s => s with
            {
                FavoriteTeams = box.IsChecked == true
                    ? [.. s.FavoriteTeams.Where(t => t != team.Abbreviation), team.Abbreviation]
                    : [.. s.FavoriteTeams.Where(t => t != team.Abbreviation)],
            });
            Teams.Children.Add(box);
        }

        SideRight.IsChecked = settings.Side == WidgetSide.Right;
        SideLeft.IsChecked = settings.Side == WidgetSide.Left;
        SideRight.Checked += (_, _) => change(s => s with { Side = WidgetSide.Right });
        SideLeft.Checked += (_, _) => change(s => s with { Side = WidgetSide.Left });

        StartWithWindows.IsChecked = Autostart.IsEnabled;
        StartWithWindows.Click += (_, _) =>
        {
            try { Autostart.Set(StartWithWindows.IsChecked == true); }
            catch (Exception e) when (e is UnauthorizedAccessException or System.Security.SecurityException or System.IO.IOException)
            {
                StartWithWindows.IsChecked = Autostart.IsEnabled;
                MessageBox.Show(this, "Windows không cho đổi mục khởi động: " + e.Message, Title);
            }
        };
    }
}
