<?php

namespace Rhymix\Modules\Moonster_mearicut\Controllers;

use Context;
use Rhymix\Modules\Moonster_mearicut\Models\Config;
use Rhymix\Modules\Moonster_mearicut\Models\License;
use Rhymix\Modules\Moonster_mearicut\Models\Pc;
use Rhymix\Modules\Moonster_mearicut\Models\Ticket;

/**
 * PC 앱이 부르는 곳 (JSON)
 *   Redeem: 실행 버튼의 1회용 표 → PC 등록 + PC 키
 *   Check : PC 키 → 지금도 쓸 수 있는지 (앱을 켤 때, 켜 둔 동안 1시간마다)
 */
class App extends Base
{
	public function procMoonster_mearicutAppRedeem()
	{
		$machine = (string)Context::get('machine');
		if (!preg_match('/^[0-9a-f]{64}$/', $machine))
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
		[$key, $error] = Pc::register($member_srl, $license['pc_limit'], $machine, self::_pcName(), self::_version());
		if ($error !== '')
		{
			self::_deny($error);
		}
		self::_send(['key' => $key] + self::_pass($license));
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
		Pc::touch((int)$pc->pc_srl, self::_version());
		self::_send(self::_pass($license));
	}

	/**
	 * 앱이 보관하는 사용 허가. 만료일이 가까우면 인터넷 없이 쓰는 시간도 만료일에서 끝난다
	 */
	private static function _pass(array $license): array
	{
		$config = Config::getConfig();
		$seconds = $config->pass_hours * 3600;
		if ($license['expire'] !== '')
		{
			$seconds = min($seconds, strtotime($license['expire'] . ' 23:59:59') - time());
		}
		return [
			'ok' => true,
			'name' => (string)$license['member']->nick_name,
			'expire' => $license['expire'],
			'pass_seconds' => max(0, $seconds),
			'direct_open' => $config->direct_open,
		];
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
