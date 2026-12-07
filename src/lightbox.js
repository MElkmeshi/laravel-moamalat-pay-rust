(function () {
    function open(settings, configure) {
        var completed = false;
        var log = function (data) {
            if (settings.debug) {
                console.log(data);
            }
        };

        configure.completeCallback = function (data) {
            completed = true;
            window.dispatchEvent(new CustomEvent("moamalatCompleted", { detail: data }));
            log({ status: "completed", data: data });
        };
        configure.errorCallback = function (error) {
            window.dispatchEvent(new CustomEvent("moamalatError", { detail: error }));
            log({ status: "error", error: error });
        };
        configure.cancelCallback = function () {
            if (!settings.enableCancelEventOnSuccess && completed) {
                return;
            }
            window.dispatchEvent(new CustomEvent("moamalatCancel"));
            log({ status: "canceled" });
        };

        Lightbox.Checkout.configure = configure;
        Lightbox.Checkout.showLightbox();
    }

    window.MoamalatPayCheckout = function (configure, enableCancelEventOnSuccess, debug) {
        open({ enableCancelEventOnSuccess: enableCancelEventOnSuccess, debug: debug }, configure);
    };

    window.MoamalatPayInit = function (settings) {
        window._moamalatPay = {
            amount: 0,
            merchantReference: "",
            pay: async function (amount, merchantReference) {
                if (amount !== undefined && amount !== null) {
                    this.amount = amount;
                }
                if (merchantReference !== undefined && merchantReference !== null) {
                    this.merchantReference = merchantReference;
                }
                if (settings.debug) {
                    console.log("Starting pay, mode => " + settings.mode);
                }

                var url = new URL(settings.secureKeyUrl, window.location.href);
                url.searchParams.set("MID", settings.merchantId);
                url.searchParams.set("TID", settings.terminalId);
                url.searchParams.set("amount", this.amount);
                url.searchParams.set("merchantReference", this.merchantReference);

                var response = await fetch(url);
                if (!response.ok) {
                    throw new Error("Failed to fetch secureHash from server. Status: " + response.status);
                }
                var secureKey = await response.json();

                open(settings, {
                    MID: settings.merchantId,
                    TID: settings.terminalId,
                    AmountTrxn: this.amount,
                    MerchantReference: this.merchantReference,
                    TrxDateTime: secureKey.DateTimeLocalTrxn,
                    SecureHash: secureKey.secureHash
                });
            }
        };
    };
})();
