<?php

namespace Rhymix\Modules\Moonster_mearicut\Models;

/**
 * 회원이 메아리컷을 쓰는 PC. 앱은 PC 키로 확인하고, DB 에는 키의 sha256 만 둔다
 */
class Pc
{
	/**
	 * PC 를 등록하고 새 키를 준다. 이미 있는 PC 면 키만 바꾼다
	 *
	 * @return array [키 또는 '', 거절 코드]
	 */
	public static function register(int $member_srl, int $limit, string $machine, string $name, string $version, int $pass_until): array
	{
		$pcs = self::getByMember($member_srl);
		$key = bin2hex(random_bytes(32));
		$args = [
			'key_hash' => hash('sha256', $key),
			'pc_name' => $name,
			'app_version' => $version,
			'ip' => \RX_CLIENT_IP,
			'last_check' => date('YmdHis'),
			'pass_until' => $pass_until,
		];
		foreach ($pcs as $pc)
		{
			if (hash_equals((string)$pc->machine, $machine))
			{
				if ($pc->blocked === 'Y')
				{
					return ['', 'pc_blocked'];
				}
				$output = executeQuery('moonster_mearicut.updatePcKey', $args + ['pc_srl' => $pc->pc_srl]);
				return $output->toBool() ? [$key, ''] : ['', 'server'];
			}
		}
		if ($limit > 0 && count($pcs) >= $limit)
		{
			return ['', 'pc_limit'];
		}
		$output = executeQuery('moonster_mearicut.insertPc', $args + [
			'pc_srl' => getNextSequence(),
			'member_srl' => $member_srl,
			'machine' => $machine,
			'regdate' => date('YmdHis'),
		]);
		return $output->toBool() ? [$key, ''] : ['', 'server'];
	}

	public static function getByKey(string $key): ?object
	{
		if (!preg_match('/^[0-9a-f]{64}$/', $key))
		{
			return null;
		}
		$output = executeQuery('moonster_mearicut.getPcByKey', ['key_hash' => hash('sha256', $key)]);
		return ($output->toBool() && is_object($output->data) && isset($output->data->pc_srl)) ? $output->data : null;
	}

	public static function getByMember(int $member_srl): array
	{
		$output = executeQueryArray('moonster_mearicut.getPcsByMember', ['member_srl' => $member_srl]);
		return $output->toBool() ? (array)$output->data : [];
	}

	public static function getList(): array
	{
		$output = executeQueryArray('moonster_mearicut.getPcs', new \stdClass);
		return $output->toBool() ? (array)$output->data : [];
	}

	public static function touch(int $pc_srl, string $version, int $pass_until): void
	{
		executeQuery('moonster_mearicut.updatePcSeen', [
			'pc_srl' => $pc_srl,
			'app_version' => $version,
			'ip' => \RX_CLIENT_IP,
			'last_check' => date('YmdHis'),
			'pass_until' => $pass_until,
		]);
	}

	public static function setBlocked(int $pc_srl, bool $blocked): void
	{
		executeQuery('moonster_mearicut.updatePcBlocked', ['pc_srl' => $pc_srl, 'blocked' => $blocked ? 'Y' : 'N']);
	}

	public static function delete(int $pc_srl): void
	{
		executeQuery('moonster_mearicut.deletePc', ['pc_srl' => $pc_srl]);
	}
}
