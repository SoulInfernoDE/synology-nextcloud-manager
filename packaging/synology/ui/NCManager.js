// Opens Manager for Nextcloud in a DSM window. The app is a page of its own
// in a frame, so DSM's styles and the app's do not meet.
Ext.namespace("SYNO.SDS.NCManager");

Ext.define("SYNO.SDS.NCManager.Application", {
  extend: "SYNO.SDS.AppInstance",
  appWindowName: "SYNO.SDS.NCManager.MainWindow",
  constructor: function () {
    this.callParent(arguments);
  }
});

Ext.define("SYNO.SDS.NCManager.MainWindow", {
  extend: "SYNO.SDS.AppWindow",
  constructor: function (config) {
    this.appInstance = config.appInstance;
    var base = (this.jsConfig && this.jsConfig.jsBaseURL) || "webman/3rdparty/NCManager";
    var lang = (SYNO.SDS.Session && SYNO.SDS.Session.lang) || "enu";
    SYNO.SDS.NCManager.MainWindow.superclass.constructor.call(this, Ext.apply({
      layout: "fit",
      resizable: true,
      cls: "syno-app-win",
      maximizable: true,
      minimizable: true,
      width: 1100,
      height: 760,
      minWidth: 640,
      minHeight: 480,
      html: '<iframe src="' + base + '/index.html?dsm=1&lang=' + encodeURIComponent(lang) + '&v=' + Date.now() +
        '" style="width:100%;height:100%;border:none;margin:0" title="Manager for Nextcloud"></iframe>'
    }, config));
  },
  onClose: function () {
    SYNO.SDS.NCManager.MainWindow.superclass.onClose.apply(this, arguments);
    this.doClose();
    return true;
  }
});
