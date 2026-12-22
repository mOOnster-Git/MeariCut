<?php

namespace Rhymix\Modules\Moonster_mearicut\Controllers;

/**
 * 메아리컷 실행 공통
 */
class Base extends \ModuleObject
{
	/**
	 * JSON 만 쓰고 끝낸다
	 */
	protected static function _send(array $data, int $status = 200): void
	{
		while (ob_get_level())
		{
			ob_end_clean();
		}
		http_response_code($status);
		header('Content-Type: application/json; charset=UTF-8');
		header('Cache-Control: no-store, private');
		echo json_encode($data, JSON_UNESCAPED_UNICODE | JSON_UNESCAPED_SLASHES);
		exit;
	}

	/**
	 * 거절 응답: 앱과 버튼은 error 코드로 갈라지고 message 를 그대로 보여 준다
	 */
	protected static function _deny(string $code, array $extra = []): void
	{
		self::_send(['ok' => false, 'error' => $code, 'message' => lang('moonster_mearicut.deny_' . $code)] + $extra, 403);
	}
}
