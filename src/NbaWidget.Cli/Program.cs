// Prints live scores to the console: a quick way to check the feed without the widget.
using NbaWidget.Core;

using var stop = new CancellationTokenSource();
Console.CancelKeyPress += (_, e) => { e.Cancel = true; stop.Cancel(); };

using var http = EspnProvider.CreateHttpClient();
var polling = new PollingService(new EspnProvider(http));
polling.Updated += snapshot =>
{
    Console.WriteLine($"--- {DateTime.Now:HH:mm:ss} {snapshot.Error}");
    foreach (var g in snapshot.Games ?? [])
    {
        var middle = g.HasScore ? $"{g.Away.Score,3} - {g.Home.Score,-3}" : "    @    ";
        Console.WriteLine($"{g.Away.Abbreviation,4} {middle} {g.Home.Abbreviation,-4} {g.DisplayStatus(TimeZoneInfo.Local, DateTimeOffset.Now)}");
    }
};
await polling.RunAsync(stop.Token);
