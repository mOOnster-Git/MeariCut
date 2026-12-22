/* 메아리컷 실행 (mOOnster) */
(function () {
	var launch = document.getElementById('mrc_launch');
	if (!launch) return;
	var run = document.getElementById('mrc_run');
	var setup = document.getElementById('mrc_setup');
	var hint = document.getElementById('mrc_hint');
	var error = document.getElementById('mrc_error');
	var download = document.getElementById('mrc_download');

	function fail(message) {
		error.textContent = message;
		error.hidden = false;
	}

	launch.addEventListener('click', function () {
		var form = new FormData();
		form.append('module', 'moonster_mearicut');
		form.append('act', 'procMoonster_mearicutLaunch');
		if (typeof getCSRFToken === 'function') form.append('_rx_csrf_token', getCSRFToken());
		launch.disabled = true;
		error.hidden = true;
		fetch(window.request_uri || '/', { method: 'POST', body: form, credentials: 'same-origin' })
			.then(function (r) { return r.json(); })
			.then(function (data) {
				if (!data.ok) return fail(data.message || '실행하지 못했어요. 새로고침한 뒤 다시 눌러 주세요.');
				hint.textContent = "브라우저가 물으면 '열기'를 눌러 주세요. 안 열리면 아래에서 프로그램을 내려받으세요.";
				launch.textContent = '다시 실행';
				window.location.href = data.url;
			})
			.catch(function () { fail('로그인이 풀렸거나 연결이 끊겼어요. 새로고침한 뒤 다시 눌러 주세요.'); })
			.then(function () { launch.disabled = false; });
	});

	document.getElementById('mrc_setup_open').addEventListener('click', function () {
		run.hidden = true;
		setup.hidden = false;
		document.getElementById('mrc_setup_title').focus();
		download.click();
	});
	document.getElementById('mrc_setup_done').addEventListener('click', function () {
		setup.hidden = true;
		run.hidden = false;
		launch.focus();
	});
})();
