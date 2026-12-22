<?php

namespace Rhymix\Modules\Moonster_mearicut\Controllers;

use Context;
use Rhymix\Modules\Moonster_mearicut\Models\Config;
use Rhymix\Modules\Moonster_mearicut\Models\License;
use Rhymix\Modules\Moonster_mearicut\Models\Pc;
use Rhymix\Modules\Moonster_mearicut\Models\Sign;
use Rhymix\Modules\Moonster_mearicut\Models\Ticket;

/**
 * PC 앱이 부르는 곳 (JSON)
 *   Redeem: 실행 버튼의 1회용 표 → PC 등록 + PC 키
 *   Check : PC 키 → 지금도 쓸 수 있는지 (앱을 켤 때, 켜 둔 동안 1시간마다)
 *   Key   : 서명 공개키. 앱을 빌드할 때 넣는다
 *
 * 앱은 서명된 사용 허가(pass)만 믿는다. 앱이 보낸 nonce 를 함께 서명해 예전 답을 다시 쓸 수 없다
 */
class App extends Base
{
	public function procMoonster_mearicutAppRedeem()
	{
		$machine = (string)Context::get('machine');
		if (!preg_match('/^[0-9a-f]{64}$/', $machine) || !preg_match('/^[0-9a-f]{32}$/', (string)Context::get('nonce')))
		{
			self::_deny('request');
		}
		$member_srl = Ticket::consume((string)Context::get('ticket'));
		if (!$member_srl)
		{
			self::_deny('ticket');
		}
		$license = License::check($member_srl);
		if (!$license['ok'])
		{
			self::_deny($license['error']);
		}
		$until = time() + self::_passSeconds($license);
		$signed = self::_sign($license, $machine, $until);
		[$key, $error] = Pc::register($member_srl, $license['pc_limit'], $machine, self::_pcName(), self::_version(), $until);
		if ($error !== '')
		{
			self::_deny($error);
		}
		self::_send(['ok' => true, 'key' => $key] + $signed);
	}

	public function procMoonster_mearicutAppCheck()
	{
		$pc = Pc::getByKey((string)($_SERVER['HTTP_X_MEARICUT_KEY'] ?? ''));
		if (!$pc || !hash_equals((string)$pc->machine, (string)Context::get('machine')))
		{
			self::_deny('key');
		}
		if ($pc->blocked === 'Y')
		{
			self::_deny('pc_blocked');
		}
		$license = License::check((int)$pc->member_srl);
		if (!$license['ok'])
		{
			self::_deny($license['error']);
		}
		// 바로 열기가 꺼져 있으면 허가는 홈페이지에서 실행할 때만 늘어난다. 만료일이나 시간을 줄인 것은 바로 반영
		$until = time() + self::_passSeconds($license);
		if (!Config::getConfig()->direct_open)
		{
			$until = min($until, (int)$pc->pass_until);
		}
		$signed = self::_sign($license, (string)$pc->machine, $until);
		Pc::touch((int)$pc->pc_srl, self::_version(), $until);
		self::_send(['ok' => true] + $signed);
	}

	public function dispMoonster_mearicutAppKey()
	{
		self::_send(['ok' => Sign::hasKey(), 'public_key' => Sign::publicKey()]);
	}

	/** 인터넷 없이 쓰는 시간. 만료일이 가까우면 만료일에서 끝난다 */
	private static function _passSeconds(array $license): int
	{
		$seconds = Config::getConfig()->pass_hours * 3600;
		if ($license['expire'] !== '')
		{
			$seconds = min($seconds, strtotime($license['expire'] . ' 23:59:59') - time());
		}
		return max(0, $seconds);
	}

	/** 앱이 그대로 보관하고, 켤 때마다 서명을 확인하는 사용 허가 */
	private static function _sign(array $license, string $machine, int $until): array
	{
		$nonce = (string)Context::get('nonce');
		if (!preg_match('/^[0-9a-f]{32}$/', $nonce))
		{
			self::_deny('request');
		}
		$pass = json_encode([
			'nonce' => $nonce,
			'machine' => $machine,
			'name' => (string)$license['member']->nick_name,
			'expire' => $license['expire'],
			'issued' => time(),
			'until' => $until,
		], JSON_UNESCAPED_UNICODE | JSON_UNESCAPED_SLASHES | JSON_INVALID_UTF8_SUBSTITUTE);
		$sign = Sign::sign($pass);
		if ($sign === '')
		{
			self::_deny('server');
		}
		return ['pass' => $pass, 'sign' => $sign];
	}

	private static function _pcName(): string
	{
		$name = preg_replace('/[^\p{L}\p{N} ._()-]/u', '', (string)Context::get('pc_name'));
		return mb_substr(trim((string)$name), 0, 40) ?: 'PC';
	}

	private static function _version(): string
	{
		return substr(preg_replace('/[^0-9A-Za-z.-]/', '', (string)Context::get('version')), 0, 20);
	}
}
