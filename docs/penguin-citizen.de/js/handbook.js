// Handbook - Dynamic sidebar TOC and utilities
(function () {
  const chapters = [
    { href: 'index.html', title: 'Overview', titleDe: 'Übersicht' },
    { href: 'getting-started.html', title: 'Getting Started', titleDe: 'Erste Schritte' },
    { href: 'installation.html', title: 'Setup', titleDe: 'Einrichtung' },
    { href: 'launching.html', title: 'Play', titleDe: 'Spielen' },
    { href: 'launch-profiles.html', title: 'Launch Profiles', titleDe: 'Startprofile' },
    { href: 'tablet-cockpit.html', title: 'Tablet & Cockpit', titleDe: 'Tablet & Cockpit' },
    { href: 'wine-runners.html', title: 'Wine & DXVK', titleDe: 'Wine & DXVK' },
    { href: 'profiles.html', title: 'Game Versions & Backups', titleDe: 'Spielversionen & Sicherungen' },
    { href: 'keybindings.html', title: 'Key Bindings', titleDe: 'Tastenbelegung' },
    { href: 'usercfg.html', title: 'Graphics & Performance', titleDe: 'Grafik & Leistung' },
    { href: 'localization.html', title: 'Language', titleDe: 'Sprache' },
    { href: 'storage.html', title: 'Disk Space', titleDe: 'Speicherplatz' },
    { href: 'help.html', title: 'Help & Diagnostics', titleDe: 'Hilfe & Diagnose' },
    { href: 'settings.html', title: 'Settings', titleDe: 'Einstellungen' },
    { href: 'troubleshooting.html', title: 'Troubleshooting', titleDe: 'Fehlerbehebung' }
  ]

  function getCurrentPage () {
    var path = window.location.pathname
    var filename = path.substring(path.lastIndexOf('/') + 1) || 'index.html'
    return filename
  }

  function isGerman () {
    return window.location.pathname.indexOf('/de/') !== -1
  }

  function renderSidebar () {
    var container = document.getElementById('handbook-sidebar-nav')
    if (!container) return

    var currentPage = getCurrentPage()
    var de = isGerman()

    var html = ''
    for (var i = 0; i < chapters.length; i++) {
      var ch = chapters[i]
      var isActive = ch.href === currentPage
      var title = de ? ch.titleDe : ch.title
      html += '<li><a href="' + ch.href + '"' + (isActive ? ' class="active"' : '') + '>' + title + '</a></li>'
    }
    container.innerHTML = html
  }

  function initMobileToggle () {
    var toggle = document.getElementById('handbook-mobile-toggle')
    var sidebar = document.getElementById('handbook-sidebar')
    if (!toggle || !sidebar) return

    toggle.addEventListener('click', function () {
      sidebar.classList.toggle('open')
      toggle.classList.toggle('open')
    })
  }

  document.addEventListener('DOMContentLoaded', function () {
    renderSidebar()
    initMobileToggle()
  })
})()
